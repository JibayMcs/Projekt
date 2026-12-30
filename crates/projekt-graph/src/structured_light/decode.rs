//! Reads the codes, one frame at a time.
//!
//! Each bit compares an image with its inverse, so neither the ambient light nor the colour of the
//! wall matters. The exposure may change between the two: their gain is estimated from the whole
//! frame, since the sum of an image and its inverse is the same light whatever the image. The
//! contrast of a pixel, over that sum, is then the same for all the bits, and a bit much weaker
//! than the others marks the edge of a stripe. Two neighbouring Gray codes differ by one bit:
//! a pixel with one weak bit is on the edge between two known cells, and more is a contradiction.

use super::map::{self, CameraMap, PixelState};
use super::{GrayFrame, MARKER, Pattern, PatternSettings, Refusal};

/// Contrast is kept as an integer, in this fraction of the light of a pixel.
const UNIT: f32 = 2000.0;
/// Under this part of the usual contrast of its pixel, a bit is weak.
const WEAK: f32 = 0.35;
/// Smallest contrast of a lit pixel, over its light.
const MIN_MODULATION: f32 = 0.03;
/// Part of the lit pixels that must be reliable.
const MIN_RELIABLE: f64 = 0.4;
/// Part of the image that must be lit.
const MIN_LIT: f64 = 0.005;
/// Most frames averaged for a step (the sums are 16 bits).
const MAX_AVERAGED: u32 = 255;
/// Pixels used to estimate the gain between two images.
const GAIN_SAMPLES: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DecodeOptions {
    /// Smallest difference between an image and its inverse, in levels (0 to 255), on average
    /// over the bits of a pixel.
    pub min_contrast: f64,
    /// Level from which a pixel is saturated.
    pub saturation: u8,
    /// Largest accepted move of the camera during the sequence, in camera pixels.
    pub max_motion: f64,
}

impl Default for DecodeOptions {
    fn default() -> Self {
        Self { min_contrast: 8.0, saturation: 250, max_motion: 0.75 }
    }
}

/// The two weakest bits read by the pixels along one axis, and the code itself.
#[derive(Debug)]
struct Axis {
    codes: Vec<u16>,
    weakest: Vec<u16>,
    second: Vec<u16>,
    weakest_bit: Vec<u8>,
}

impl Axis {
    fn new(pixels: usize) -> Self {
        Self { codes: vec![0; pixels], weakest: vec![u16::MAX; pixels], second: vec![u16::MAX; pixels], weakest_bit: vec![0; pixels] }
    }

    fn memory_bytes(&self) -> usize {
        2 * (self.codes.capacity() + self.weakest.capacity() + self.second.capacity()) + self.weakest_bit.capacity()
    }

    /// Position in half cells: an odd number is the centre of a cell, an even one the edge
    /// between two. `None` if the bits contradict one another.
    fn position(&self, i: usize, limit: f32, cells: u32) -> Option<i32> {
        let mut cell = u32::from(self.codes[i]);
        for shift in [8, 4, 2, 1] {
            cell ^= cell >> shift;
        }
        if f32::from(self.second[i]) < limit {
            return None;
        }
        if f32::from(self.weakest[i]) >= limit {
            return (cell < cells).then_some(2 * cell as i32 + 1);
        }
        // The other reading of the weak bit flips the bits under it too.
        let other = cell ^ ((2 << self.weakest_bit[i]) - 1);
        let edge = cell.max(other);
        (cell.abs_diff(other) == 1 && edge < cells).then_some(2 * edge as i32)
    }
}

/// Second reading of the video: receives the frames of a [`super::VideoPlan`], in order.
///
/// All the memory is allocated by [`Decoder::new`]: 27 bytes per camera pixel, whatever the number
/// of frames.
#[derive(Debug)]
pub struct Decoder {
    settings: PatternSettings,
    options: DecodeOptions,
    sequence: Vec<Pattern>,
    size: [usize; 2],
    /// Step being received, and number of frames summed for it.
    step: usize,
    count: u32,
    /// Sums of the frames of the image and of its inverse, and number of frames of the image.
    image: Vec<u16>,
    inverse: Vec<u16>,
    image_count: u32,
    /// White and black images, on the pixels used for the gain.
    samples: Vec<usize>,
    white: Vec<f32>,
    black: Vec<f32>,
    axes: [Axis; 2],
    /// Sums over the pairs of the contrast (in [`UNIT`]) and of the difference (in eighths of level).
    contrast: Vec<u16>,
    difference: Vec<u16>,
    saturated: Vec<u8>,
    /// Pairs read, without the second view of the control bits.
    pairs: u16,
    /// Contrast of the control bits on their first view.
    control: [Vec<i16>; 2],
    motion: f64,
}

impl Decoder {
    /// Decoder of images of `size` pixels.
    pub fn new(settings: &PatternSettings, options: &DecodeOptions, size: [usize; 2]) -> Result<Self, Refusal> {
        settings.validate()?;
        if size.iter().any(|s| !(16..=super::MAX_CAMERA_SIDE).contains(s)) {
            return Err(Refusal::InvalidFrame);
        }
        let pixels = size[0] * size[1];
        // A step that shares no factor with the width, so as not to stay on the same columns.
        let mut stride = (pixels / GAIN_SAMPLES).max(1);
        while (2..=stride).any(|d| stride.is_multiple_of(d) && size[0].is_multiple_of(d)) {
            stride += 1;
        }
        Ok(Self {
            settings: *settings,
            options: *options,
            sequence: settings.sequence(),
            size,
            step: MARKER.len(),
            count: 0,
            image: vec![0; pixels],
            inverse: vec![0; pixels],
            image_count: 0,
            samples: (0..pixels).step_by(stride).collect(),
            white: Vec::new(),
            black: Vec::new(),
            axes: [Axis::new(pixels), Axis::new(pixels)],
            contrast: vec![0; pixels],
            difference: vec![0; pixels],
            saturated: vec![0; pixels],
            pairs: 0,
            control: [vec![0; pixels], vec![0; pixels]],
            motion: 0.0,
        })
    }

    /// Memory held, in bytes.
    pub fn memory_bytes(&self) -> usize {
        let words = self.image.capacity() + self.inverse.capacity() + self.contrast.capacity() + self.difference.capacity();
        let control = self.control.iter().map(Vec::capacity).sum::<usize>();
        let axes = self.axes.iter().map(Axis::memory_bytes).sum::<usize>();
        let samples = 8 * self.samples.capacity() + 4 * (self.white.capacity() + self.black.capacity());
        2 * (words + control) + axes + self.saturated.capacity() + samples
    }

    /// Adds a stable frame of a step of [`PatternSettings::sequence`]. The steps must come in
    /// order; those of the markers are ignored.
    pub fn push(&mut self, step: usize, frame: GrayFrame<'_>) -> Result<(), Refusal> {
        frame.checked_size(Some(self.size))?;
        if step < MARKER.len() || step >= self.sequence.len() - MARKER.len() {
            return Ok(());
        }
        if step < self.step {
            return Err(Refusal::Interrupted { step: Some(step) });
        }
        while self.step < step {
            self.close_step()?;
        }
        if self.count == MAX_AVERAGED {
            return Ok(());
        }
        let sums = if self.is_inverse() { &mut self.inverse } else { &mut self.image };
        if self.count == 0 {
            sums.iter_mut().zip(frame.pixels).for_each(|(s, v)| *s = u16::from(*v));
        } else {
            sums.iter_mut().zip(frame.pixels).for_each(|(s, v)| *s += u16::from(*v));
        }
        self.count += 1;
        Ok(())
    }

    fn is_inverse(&self) -> bool {
        matches!(self.sequence[self.step], Pattern::Columns { inverse: true, .. } | Pattern::Rows { inverse: true, .. })
    }

    /// Uses the frames received for the current step and goes to the next.
    fn close_step(&mut self) -> Result<(), Refusal> {
        if self.count == 0 {
            return Err(Refusal::MissingFrames { step: self.step });
        }
        let read = |sums: &[u16], samples: &[usize], count: u32| samples.iter().map(|i| f32::from(sums[*i]) / count as f32).collect();
        match self.sequence[self.step] {
            Pattern::White => self.white = read(&self.image, &self.samples, self.count),
            Pattern::Black => self.black = read(&self.image, &self.samples, self.count),
            Pattern::Columns { inverse: false, .. } | Pattern::Rows { inverse: false, .. } => self.image_count = self.count,
            Pattern::Columns { bit, .. } => self.read_pair(0, bit),
            Pattern::Rows { bit, .. } => self.read_pair(1, bit),
        }
        self.step += 1;
        self.count = 0;
        Ok(())
    }

    /// Compares an image and its inverse.
    fn read_pair(&mut self, axis: usize, bit: u32) {
        let gain = self.gain();
        let scale = [1.0 / self.image_count as f32, 1.0 / self.count as f32];
        let saturation = f32::from(self.options.saturation);
        let control = self.settings.control_bits()[axis] == bit;
        // The control bits are read twice.
        let second_view = self.step >= self.sequence.len() - MARKER.len() - 4;
        let light = |i: usize| (f32::from(self.image[i]) * scale[0], f32::from(self.inverse[i]) * scale[1]);
        if second_view {
            let contrast = |i: usize| {
                let (a, b) = light(i);
                (a - gain * b) / (a + gain * b).max(1.0) * UNIT
            };
            self.motion = self.motion.max(self.motion_since(&self.control[axis], contrast));
            return;
        }
        let codes = &mut self.axes[axis];
        for i in 0..self.image.len() {
            let (a, b) = (f32::from(self.image[i]) * scale[0], f32::from(self.inverse[i]) * scale[1]);
            let difference = a - gain * b;
            let contrast = difference / (a + gain * b).max(1.0) * UNIT;
            codes.codes[i] |= u16::from(difference > 0.0) << bit;
            let strength = contrast.abs() as u16;
            if strength < codes.weakest[i] {
                codes.second[i] = codes.weakest[i];
                codes.weakest[i] = strength;
                codes.weakest_bit[i] = bit as u8;
            } else if strength < codes.second[i] {
                codes.second[i] = strength;
            }
            self.contrast[i] += strength;
            self.difference[i] += (difference.abs().min(255.0) * 8.0) as u16;
            self.saturated[i] += u8::from(a.max(b) >= saturation);
            if control {
                self.control[axis][i] = contrast as i16;
            }
        }
        self.pairs += 1;
    }

    /// Exposure of the image over the one of its inverse.
    ///
    /// For every pixel, `image + gain * inverse` is a mix of the white and black images, the same
    /// for all the pixels. Solved for the image, then for the inverse, so that the noise biases
    /// the two estimates in opposite ways.
    fn gain(&self) -> f32 {
        // Pulls the solution to equal exposures when the pixels do not determine it.
        const PRIOR: f64 = 16.0;
        let limit = f32::from(self.options.saturation).min(250.0);
        let mut moments = [[0.0f64; 4]; 4];
        let mut count = 0.0;
        for (sample, i) in self.samples.iter().enumerate() {
            let values = [
                self.white[sample],
                self.black[sample],
                f32::from(self.image[*i]) / self.image_count as f32,
                f32::from(self.inverse[*i]) / self.count as f32,
            ];
            if values.iter().any(|v| *v >= limit) {
                continue;
            }
            count += 1.0;
            for a in 0..4 {
                for b in 0..4 {
                    moments[a][b] += f64::from(values[a] * values[b]);
                }
            }
        }
        if count < 50.0 {
            return 1.0;
        }
        let pull = PRIOR * count;
        // `target = white + black - other`, up to the three factors.
        let solve = |target: usize, other: usize| -> Option<f64> {
            let known = [0, 1, other];
            let prior = [1.0, 1.0, -1.0];
            let mut matrix = vec![[0.0; 4]; 3];
            for r in 0..3 {
                for c in 0..3 {
                    matrix[r][c] = moments[known[r]][known[c]] + if r == c { pull } else { 0.0 };
                }
                matrix[r][3] = moments[known[r]][target] + pull * prior[r];
            }
            map::solve_linear(&mut matrix).map(|x| -x[2])
        };
        match (solve(2, 3), solve(3, 2)) {
            (Some(a), Some(b)) if a > 0.05 && b > 0.05 => (a / b).sqrt().clamp(0.25, 4.0) as f32,
            _ => 1.0,
        }
    }

    /// Move of the image since the first view of a control image, in camera pixels.
    ///
    /// The area swept by the edges of the stripes, over their length: exact for any move shorter
    /// than a stripe, sharp or blurred.
    fn motion_since(&self, first: &[i16], second: impl Fn(usize) -> f32) -> f64 {
        const EDGE: f32 = 0.25;
        let width = self.size[0];
        let usual = |i: usize| {
            let mean = f32::from(self.contrast[i]) / f32::from(self.pairs);
            let levels = f32::from(self.difference[i]) / 8.0 / f32::from(self.pairs);
            (mean >= MIN_MODULATION * UNIT && f64::from(levels) >= self.options.min_contrast).then_some(mean)
        };
        let (mut swept, mut length) = (0.0f64, 0.0f64);
        for y in 0..self.size[1] - 1 {
            for x in 0..width - 1 {
                let i = y * width + x;
                let (Some(mean), Some(_), Some(_)) = (usual(i), usual(i + 1), usual(i + width)) else { continue };
                let here = f32::from(first[i]);
                let slope = (f32::from(first[i + 1]) - here).hypot(f32::from(first[i + width]) - here) / mean;
                let change = (second(i) - here).abs() / mean;
                // Below, it is noise.
                if slope > EDGE {
                    length += f64::from(slope);
                }
                if change > EDGE {
                    swept += f64::from(change);
                }
            }
        }
        if length > 0.0 { swept / length } else { 0.0 }
    }

    /// The map, once the frames of all the steps were given.
    pub fn finish(mut self) -> Result<CameraMap, Refusal> {
        while self.step < self.sequence.len() - MARKER.len() {
            self.close_step()?;
        }
        // Kept until the end only by the comparison of the frames.
        for unused in [&mut self.image, &mut self.inverse] {
            *unused = Vec::new();
        }
        self.control = [Vec::new(), Vec::new()];

        let pixels = self.size[0] * self.size[1];
        let cells = self.settings.cells();
        let pairs = f32::from(self.pairs);
        let mut states = vec![PixelState::Unlit; pixels];
        let mut positions = [vec![0i32; 0], vec![0i32; 0]];
        positions.iter_mut().for_each(|p| p.reserve_exact(pixels));
        let mut finest_weak = 0usize;
        for (i, state) in states.iter_mut().enumerate() {
            let mean = f32::from(self.contrast[i]) / pairs;
            let levels = f64::from(self.difference[i]) / 8.0 / f64::from(self.pairs);
            let limit = WEAK * mean;
            let read = |axis: usize| self.axes[axis].position(i, limit, cells[axis]);
            let mut position = [0, 0];
            // A few saturated frames while the exposure settles do not matter.
            *state = if u16::from(self.saturated[i]) * 4 > self.pairs {
                PixelState::Saturated
            } else if mean < MIN_MODULATION * UNIT || levels < self.options.min_contrast {
                PixelState::Unlit
            } else if let (Some(u), Some(v)) = (read(0), read(1)) {
                position = [u, v];
                PixelState::Raw
            } else {
                let fine = |a: &Axis| a.weakest_bit[i] <= 1 && f32::from(a.weakest[i]) < limit;
                finest_weak += usize::from(self.axes.iter().any(fine));
                PixelState::Incoherent
            };
            positions[0].push(position[0]);
            positions[1].push(position[1]);
        }
        let motion = self.motion;
        let count = |wanted: PixelState| states.iter().filter(|s| **s == wanted).count() as f64;
        let (saturated, incoherent, raw) = (count(PixelState::Saturated), count(PixelState::Incoherent), count(PixelState::Raw));
        let lit = raw + incoherent;
        if lit + saturated < MIN_LIT * pixels as f64 {
            return Err(Refusal::TooDark);
        }
        if saturated > lit {
            return Err(Refusal::Overexposed);
        }
        if motion > self.options.max_motion {
            return Err(Refusal::CameraMoved { pixels: motion });
        }
        let refusal = if finest_weak as f64 > 0.5 * incoherent { Refusal::StripesTooFine } else { Refusal::Incoherent };
        if raw < MIN_RELIABLE * lit {
            return Err(refusal);
        }
        let (settings, size) = (self.settings, self.size);
        drop(self);
        let map = CameraMap::build(&settings, size, states, positions, motion)?;
        if (map.stats.reliable as f64) < MIN_RELIABLE * lit {
            return Err(refusal);
        }
        Ok(map)
    }
}
