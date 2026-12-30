//! Finds the sequence in a video whose clock is not the one of the projection.
//!
//! The first reading keeps a grid of isolated pixels per frame: averaged blocks would hide the
//! change between fine stripes and their inverse. The markers give the start and the end, then
//! every change of image is located to fit the offset and the speed between the two clocks, and
//! to check that no image is missing.

use super::{CameraMap, DecodeOptions, Decoder, GrayFrame, MARKER, Pattern, PatternSettings, Refusal};

/// Points kept per frame, across and down.
const GRID: [usize; 2] = [48, 32];
const POINTS: usize = GRID[0] * GRID[1];
/// Range of levels over the video from which a point sees the projection.
const RESPONSE: u8 = 10;
/// Score of a marker (1: perfect) from which it is recognized.
const MARKER_SCORE: f64 = 0.45;
/// Largest difference of speed between the two clocks.
const SPEED: f64 = 0.005;
/// Part of a step where its image is read: the start is left to the transition.
const STABLE: [f64; 2] = [0.25, 0.85];
/// Most frames averaged for a step.
const FRAMES_PER_STEP: usize = 4;

/// First reading of the video. Memory: [`VideoScan::MAX_FRAMES`] times 1.5 KB at most, whatever
/// the size of the images.
#[derive(Debug)]
pub struct VideoScan {
    settings: PatternSettings,
    sequence: Vec<Pattern>,
    size: Option<[usize; 2]>,
    /// Frames received.
    count: usize,
    /// Frames kept: index in the video, time, and `POINTS` levels each.
    indices: Vec<usize>,
    times: Vec<f64>,
    levels: Vec<u8>,
}

/// A frame to decode.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlannedFrame {
    /// Index of the frame in the video, from 0.
    pub frame: usize,
    /// Step of [`PatternSettings::sequence`] it shows.
    pub step: usize,
}

/// The frames to give to the [`Decoder`].
#[derive(Debug, Clone, PartialEq)]
pub struct VideoPlan {
    /// In the order of the video.
    pub frames: Vec<PlannedFrame>,
    /// Time in the video of the start of the sequence, in seconds.
    pub start: f64,
    /// Seconds of the video per second of the projection.
    pub speed: f64,
    /// Size of the images.
    pub size: [usize; 2],
}

impl VideoScan {
    /// Longest video read, in frames (more than 5 minutes at 60 images per second).
    pub const MAX_FRAMES: usize = 20_000;

    pub fn new(settings: &PatternSettings) -> Result<Self, Refusal> {
        settings.validate()?;
        Ok(Self {
            settings: *settings,
            sequence: settings.sequence(),
            size: None,
            count: 0,
            indices: Vec::new(),
            times: Vec::new(),
            levels: Vec::new(),
        })
    }

    /// Adds the next frame, shown at `time` seconds. The frames may be unevenly spaced.
    pub fn push(&mut self, time: f64, frame: GrayFrame<'_>) -> Result<(), Refusal> {
        let [width, height] = frame.checked_size(self.size)?;
        self.size = Some([width, height]);
        let last = self.times.last().copied().unwrap_or(f64::NEG_INFINITY);
        if !time.is_finite() || time < last {
            return Err(Refusal::InvalidTimes);
        }
        let index = self.count;
        self.count += 1;
        // The same time twice: the second image adds nothing.
        if time == last {
            return Ok(());
        }
        if self.times.len() == Self::MAX_FRAMES {
            return Err(Refusal::TooLong);
        }
        self.indices.push(index);
        self.times.push(time);
        for row in 0..GRID[1] {
            let y = (2 * row + 1) * height / (2 * GRID[1]);
            // Shifted from row to row, so as not to follow the stripes.
            let shift = row * 5 % 8;
            let line = &frame.pixels[y * width..][..width];
            self.levels.extend((0..GRID[0]).map(|column| line[(8 * column + shift) * width / (8 * GRID[0])]));
        }
        Ok(())
    }

    /// Memory held, in bytes.
    pub fn memory_bytes(&self) -> usize {
        self.levels.capacity() + 8 * (self.times.capacity() + self.indices.capacity())
    }

    /// Finds the sequence and chooses the frames of each step.
    pub fn finish(self) -> Result<VideoPlan, Refusal> {
        let size = self.size.ok_or(Refusal::NothingSeen)?;
        let video = Video::new(&self)?;
        let step = self.settings.step_seconds;
        let steps = self.sequence.len();
        let (start, speed) = video.locate(step, steps)?;
        let (start, speed) = video.refine(step, &self.sequence, start, speed)?;

        let mut frames = Vec::new();
        for index in MARKER.len()..steps - MARKER.len() {
            let from = start + index as f64 * step * speed;
            let chosen = video.stable_frames(from, step * speed);
            if chosen.is_empty() {
                return Err(Refusal::MissingFrames { step: index });
            }
            frames.extend(chosen.into_iter().map(|i| PlannedFrame { frame: self.indices[i], step: index }));
        }
        Ok(VideoPlan { frames, start, speed, size })
    }
}

/// The levels of the points that see the projection.
struct Video<'a> {
    times: &'a [f64],
    points: usize,
    levels: Vec<u8>,
    /// Mean change of level between each frame and the previous one.
    changes: Vec<f64>,
}

impl<'a> Video<'a> {
    fn new(scan: &'a VideoScan) -> Result<Self, Refusal> {
        let frames = scan.times.len();
        if frames < 2 {
            return Err(Refusal::NothingSeen);
        }
        let mut column = vec![0u8; frames];
        let margin = frames / 50;
        let responds: Vec<usize> = (0..POINTS)
            .filter(|p| {
                column.iter_mut().zip(scan.levels.iter().skip(*p).step_by(POINTS)).for_each(|(c, v)| *c = *v);
                let low = *column.select_nth_unstable(margin).1;
                let high = *column.select_nth_unstable(frames - 1 - margin).1;
                high - low >= RESPONSE
            })
            .collect();
        if responds.len() < 8 {
            return Err(Refusal::NothingSeen);
        }
        let levels: Vec<u8> = scan.levels.chunks_exact(POINTS).flat_map(|f| responds.iter().map(|p| f[*p])).collect();
        let points = responds.len();
        let mut changes = vec![0.0; frames];
        for i in 1..frames {
            let (a, b) = (&levels[(i - 1) * points..][..points], &levels[i * points..][..points]);
            changes[i] = a.iter().zip(b).map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / points as f64;
        }
        Ok(Self { times: &scan.times, points, levels, changes })
    }

    /// Frames shown between two times.
    fn between(&self, from: f64, to: f64) -> std::ops::Range<usize> {
        let a = self.times.partition_point(|t| *t < from);
        a..self.times.partition_point(|t| *t <= to).max(a)
    }

    /// Mean levels of a step that starts at `from`.
    fn mean(&self, from: f64, step: f64) -> Option<Vec<f32>> {
        let range = self.between(from + STABLE[0] * step, from + STABLE[1] * step);
        if range.is_empty() {
            return None;
        }
        let stride = range.len().div_ceil(FRAMES_PER_STEP);
        let mut sums = vec![0.0; self.points];
        let mut count = 0.0;
        for i in range.step_by(stride) {
            sums.iter_mut().zip(&self.levels[i * self.points..]).for_each(|(s, v)| *s += f32::from(*v));
            count += 1.0;
        }
        sums.iter_mut().for_each(|s| *s /= count);
        Some(sums)
    }

    /// How well the frames from `start` look like a marker: the changes must all go the expected
    /// way, and nothing must change inside a run.
    fn marker_score(&self, start: f64, step: f64, reversed: bool) -> Option<f64> {
        let lit = |i: usize| MARKER[if reversed { MARKER.len() - 1 - i } else { i }];
        let (mut good, mut total) = (0.0, 0.0);
        let mut flashes = Vec::new();
        let mut previous = self.mean(start, step)?;
        for i in 1..MARKER.len() {
            let current = self.mean(start + i as f64 * step, step)?;
            let (mut signed, mut absolute) = (0.0, 0.0);
            for (a, b) in previous.iter().zip(&current) {
                signed += f64::from(b - a);
                absolute += f64::from((b - a).abs());
            }
            if lit(i - 1) == lit(i) {
                good -= absolute;
            } else {
                flashes.push(if lit(i) { signed } else { -signed });
            }
            total += absolute;
            previous = current;
        }
        // Four flashes, all there, of two levels at least: a still image is not a marker.
        good += flashes.iter().sum::<f64>();
        let largest = flashes.iter().copied().fold(0.0, f64::max);
        let complete = flashes.iter().all(|f| *f >= 0.25 * largest);
        (complete && total >= 4.0 * 2.0 * self.points as f64).then(|| good / total)
    }

    /// Possible starts of a marker, with their score.
    fn markers(&self, step: f64, reversed: bool) -> Vec<(f64, f64)> {
        let pace = step / 8.0;
        let first = self.times[0] - step;
        let count = ((self.times[self.times.len() - 1] - first) / pace) as usize + 1;
        let scores: Vec<f64> =
            (0..count).map(|i| self.marker_score(first + i as f64 * pace, step, reversed).unwrap_or(-1.0)).collect();
        let mut found = Vec::new();
        for (i, score) in scores.iter().enumerate() {
            let around = &scores[i.saturating_sub(6)..(i + 7).min(count)];
            if *score >= MARKER_SCORE && around.iter().all(|s| s <= score) {
                // Middle of the plateau.
                let equal = around.iter().filter(|s| **s >= score - 0.02).count();
                let before = scores[i.saturating_sub(6)..i].iter().filter(|s| **s >= score - 0.02).count();
                let shift = (equal as f64 - 1.0) / 2.0 - before as f64;
                found.push((first + (i as f64 + shift) * pace, *score));
            }
        }
        found
    }

    /// Start of the sequence and speed of the clock, to a fraction of a step.
    fn locate(&self, step: f64, steps: usize) -> Result<(f64, f64), Refusal> {
        let starts = self.markers(step, false);
        let ends = self.markers(step, true);
        match (starts.is_empty(), ends.is_empty()) {
            (true, true) => return Err(Refusal::MarkerNotFound),
            (true, false) => return Err(Refusal::StartMissing),
            (false, true) => return Err(Refusal::EndMissing),
            _ => {}
        }
        let length = (steps - MARKER.len()) as f64 * step;
        let pairs = starts.iter().flat_map(|s| ends.iter().map(move |e| (*s, *e)));
        let fitting = pairs.filter(|(s, e)| (e.0 - s.0 - length).abs() <= 0.6 * step + SPEED * length);
        let best = fitting.max_by(|a, b| (a.0.1 + a.1.1).total_cmp(&(b.0.1 + b.1.1)));
        match best {
            Some((s, e)) => Ok(((s.0 + e.0 - length) / 2.0, 1.0)),
            None if starts.iter().all(|s| ends.iter().all(|e| e.0 < s.0)) => {
                // Two partial recordings: the end of one, then the start of the next.
                Err(Refusal::EndMissing)
            }
            None => Err(Refusal::Interrupted { step: None }),
        }
    }

    /// Locates each change of image, fits the clock on them and checks that none is missing.
    fn refine(&self, step: f64, sequence: &[Pattern], start: f64, speed: f64) -> Result<(f64, f64), Refusal> {
        // Changes where most points change: each image to its inverse, and the flashes.
        let expected: Vec<usize> = (1..sequence.len()).filter(|i| is_opposite(sequence[i - 1], sequence[*i])).collect();
        let (mut start, mut speed) = (start, speed);
        let mut seen: Vec<(usize, f64, f64)> = Vec::new();
        for reach in [0.7, 0.45, 0.45] {
            seen.clear();
            for index in &expected {
                let at = start + *index as f64 * step * speed;
                if let Some((time, gap)) = self.change_near(at, reach * step) {
                    seen.push((*index, time, gap));
                }
            }
            if seen.len() < expected.len() / 2 {
                return Err(Refusal::Interrupted { step: None });
            }
            // Median offset first, then a line through the changes close to it.
            let mut offsets: Vec<f64> = seen.iter().map(|(i, t, _)| t - *i as f64 * step * speed).collect();
            let middle = offsets.len() / 2;
            start = *offsets.select_nth_unstable_by(middle, f64::total_cmp).1;
            let near = seen.iter().filter(|(i, t, _)| (t - start - *i as f64 * step * speed).abs() < 0.3 * step);
            if let Some((a, b)) = line(near.map(|(i, t, _)| (*i as f64 * step, *t)))
                && (b - 1.0).abs() <= SPEED
            {
                (start, speed) = (a, b);
            }
        }

        // Every change must be there, on time.
        let means: Vec<Option<Vec<f32>>> =
            (0..sequence.len()).map(|i| self.mean(start + i as f64 * step * speed, step * speed)).collect();
        let energy = |i: usize| -> Option<f64> {
            let (a, b) = (means[i - 1].as_ref()?, means[i].as_ref()?);
            Some(a.iter().zip(b).map(|(a, b)| f64::from((a - b).abs())).sum::<f64>() / self.points as f64)
        };
        let energies: Vec<Option<f64>> = expected.iter().map(|i| energy(*i)).collect();
        let mut sorted: Vec<f64> = energies.iter().flatten().copied().collect();
        sorted.sort_by(f64::total_cmp);
        let usual = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
        for (index, energy) in expected.iter().zip(&energies) {
            let Some(energy) = energy else {
                let step = if means[index - 1].is_none() { index - 1 } else { *index };
                return Err(Refusal::MissingFrames { step });
            };
            let at = start + *index as f64 * step * speed;
            let on_time = seen.iter().find(|s| s.0 == *index).is_some_and(|(_, t, gap)| (t - at).abs() <= 0.2 * step + gap / 2.0);
            if *energy < 0.2 * usual || !on_time {
                return Err(Refusal::Interrupted { step: Some(*index) });
            }
        }
        Ok((start, speed))
    }

    /// Time of the largest change of image around `at`, and time between the frames around it.
    fn change_near(&self, at: f64, reach: f64) -> Option<(f64, f64)> {
        let range = self.between(at - reach, at + reach);
        // The change into the first frame of the range may be the one searched.
        let range = range.start.max(1)..(range.end + 1).min(self.times.len());
        let largest = range.clone().max_by(|a, b| self.changes[*a].total_cmp(&self.changes[*b]))?;
        let limit = 0.3 * self.changes[largest];
        // A frame may mix the two images: the change is then spread over its two sides.
        let near = largest.saturating_sub(1).max(range.start)..(largest + 2).min(range.end);
        let (mut sum, mut weight) = (0.0, 0.0);
        for i in near {
            let w = (self.changes[i] - limit).max(0.0);
            sum += w * (self.times[i - 1] + self.times[i]) / 2.0;
            weight += w;
        }
        (weight > 0.0).then(|| (sum / weight, self.times[largest] - self.times[largest - 1]))
    }

    /// Frames closest to the middle of a step, without those that change on both sides.
    fn stable_frames(&self, from: f64, step: f64) -> Vec<usize> {
        let range = self.between(from + STABLE[0] * step, from + STABLE[1] * step);
        // Change of image at both ends of the step, against which a frame is judged.
        let around = self.between(from - 0.3 * step, from + 1.3 * step);
        let largest = around.map(|i| self.changes[i]).fold(0.0, f64::max);
        let after = |i: usize| self.changes.get(i + 1).copied().unwrap_or(0.0);
        let mut frames: Vec<usize> = range.filter(|i| self.changes[*i].min(after(*i)) <= 0.25 * largest).collect();
        let middle = from + (STABLE[0] + STABLE[1]) / 2.0 * step;
        frames.sort_by(|a, b| (self.times[*a] - middle).abs().total_cmp(&(self.times[*b] - middle).abs()));
        frames.truncate(FRAMES_PER_STEP);
        frames.sort_unstable();
        frames
    }
}

/// True if every lit pixel changes from one image to the other.
fn is_opposite(a: Pattern, b: Pattern) -> bool {
    match (a, b) {
        (Pattern::Black, Pattern::White) | (Pattern::White, Pattern::Black) => true,
        (Pattern::Columns { bit: a, inverse: false }, Pattern::Columns { bit: b, inverse: true })
        | (Pattern::Rows { bit: a, inverse: false }, Pattern::Rows { bit: b, inverse: true }) => a == b,
        _ => false,
    }
}

/// Least squares line `y = a + b x`, as `(a, b)`.
fn line(points: impl Iterator<Item = (f64, f64)>) -> Option<(f64, f64)> {
    let (mut n, mut x, mut y, mut xx, mut xy) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (px, py) in points {
        n += 1.0;
        x += px;
        y += py;
        xx += px * px;
        xy += px * py;
    }
    let spread = n * xx - x * x;
    (n >= 3.0 && spread > 1e-9).then(|| {
        let b = (n * xy - x * y) / spread;
        ((y - b * x) / n, b)
    })
}

/// Reads a video twice and gives its map. `open` starts a new reading: the frames in order, each
/// with its time in seconds. Only one frame is held at a time.
pub fn decode_video<I, P>(settings: &PatternSettings, options: &DecodeOptions, mut open: impl FnMut() -> I) -> Result<CameraMap, Refusal>
where
    I: Iterator<Item = (f64, [usize; 2], P)>,
    P: AsRef<[u8]>,
{
    let mut scan = VideoScan::new(settings)?;
    for (time, [width, height], pixels) in open() {
        scan.push(time, GrayFrame { width, height, pixels: pixels.as_ref() })?;
    }
    let plan = scan.finish()?;
    let mut decoder = Decoder::new(settings, options, plan.size)?;
    let mut wanted = plan.frames.iter().peekable();
    for (index, (_, [width, height], pixels)) in open().enumerate() {
        let Some(next) = wanted.peek() else { break };
        if next.frame == index {
            decoder.push(next.step, GrayFrame { width, height, pixels: pixels.as_ref() })?;
            wanted.next();
        }
    }
    decoder.finish()
}
