//! Measure through a camera seen by the computer, one image after the other: each is asked to
//! the [`Stage`], and read once the camera had the time to see it.
//!
//! Nothing tells when a frame was filmed, only when it arrives. The delay of the camera (USB,
//! exposure, compression) is therefore measured first, by a black and a white image.

use std::sync::Arc;
use std::time::{Duration, Instant};

use projekt_graph::structured_light::{DecodeOptions, Decoder, GrayFrame, Pattern, PatternSettings, Refusal};
use projekt_i18n::t;
use projekt_video::camera::{Camera, CameraFrame, FrameLayout, default_matrix};

use super::film::{Failure, Measured, Watch};
use super::measurement::Photo;
use super::projection::{Slide, Stage};

/// The camera is lost after this long without a frame.
const SILENCE: Duration = Duration::from_secs(2);
/// Longest time an image may take to be on screen.
const DISPLAY: Duration = Duration::from_secs(2);
/// Time left to the camera to answer to a change, exposure included, while its delay is measured.
const REACTION: Duration = Duration::from_millis(1500);
const MAX_SETTLE: Duration = Duration::from_millis(1500);
/// Time left to an image that does not come, over the usual delay.
const RETRY: Duration = Duration::from_secs(1);
/// Points of the image compared between frames.
const POINTS: usize = 4000;
/// Difference between black and white, in levels, from which a point is lit by the projector.
const LIT: i32 = 8;
/// Frames read for each image.
const FRAMES: usize = 2;
/// Longest side of the preview.
const PREVIEW: u32 = 640;

// ---- pixels ----------------------------------------------------------------------------------

/// Color of a pixel of a camera frame.
fn rgb(frame: &CameraFrame, x: usize, y: usize) -> [u8; 3] {
    let w = frame.width as usize;
    let (luma, cb, cr) = match frame.layout {
        FrameLayout::Rgba => {
            let i = (y * w + x) * 4;
            return [frame.data[i], frame.data[i + 1], frame.data[i + 2]];
        }
        FrameLayout::Yuyv => {
            let i = (y * w + (x & !1)) * 2;
            (frame.data[i + 2 * (x & 1)], frame.data[i + 1], frame.data[i + 3])
        }
        FrameLayout::Nv12 => {
            let i = w * frame.height as usize + (y / 2) * w + (x & !1);
            (frame.data[y * w + x], frame.data[i], frame.data[i + 1])
        }
    };
    let full = frame.full_range.unwrap_or(false);
    let scale = if full { 1.0 } else { 255.0 / 224.0 };
    let l = level(luma, full);
    let (cb, cr) = ((f32::from(cb) - 128.0) * scale, (f32::from(cr) - 128.0) * scale);
    let (kr, kb) = frame.matrix.unwrap_or(default_matrix(frame.height)).coefficients();
    let (r, b) = (l + 2.0 * (1.0 - kr) * cr, l + 2.0 * (1.0 - kb) * cb);
    [r, (l - kr * r - kb * b) / (1.0 - kr - kb), b].map(|c| c.clamp(0.0, 255.0) as u8)
}

fn level(luma: u8, full_range: bool) -> f32 {
    if full_range { f32::from(luma) } else { (f32::from(luma) - 16.0) * (255.0 / 219.0) }
}

/// Brightness of a pixel, 0 to 255.
fn gray(frame: &CameraFrame, i: usize) -> u8 {
    let full = frame.full_range.unwrap_or(false);
    match frame.layout {
        FrameLayout::Rgba => {
            let [r, g, b] = [0, 1, 2].map(|k| u32::from(frame.data[4 * i + k]));
            ((r * 54 + g * 183 + b * 19) >> 8) as u8
        }
        FrameLayout::Yuyv => level(frame.data[2 * i], full) as u8,
        FrameLayout::Nv12 => level(frame.data[i], full) as u8,
    }
}

fn size(frame: &CameraFrame) -> [usize; 2] {
    [frame.width as usize, frame.height as usize]
}

fn all_gray(frame: &CameraFrame) -> Vec<u8> {
    let [w, h] = size(frame);
    (0..w * h).map(|i| gray(frame, i)).collect()
}

fn photo(frame: &CameraFrame) -> Photo {
    let [width, height] = size(frame);
    let rgb = (0..height).flat_map(|y| (0..width).flat_map(move |x| rgb(frame, x, y))).collect();
    Photo { width, height, rgb }
}

/// The frame, small enough to be shown at each repaint.
pub fn preview(frame: &CameraFrame) -> egui::ColorImage {
    let step = frame.width.max(frame.height).div_ceil(PREVIEW).max(1) as usize;
    let [w, h] = size(frame).map(|s| s / step);
    let pixels = (0..h).flat_map(|y| (0..w).map(move |x| {
        let [r, g, b] = rgb(frame, x * step, y * step);
        egui::Color32::from_rgb(r, g, b)
    })).collect();
    egui::ColorImage::new([w, h], pixels)
}

/// What is wrong with the light of an image that should show the white framing image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Light {
    Good,
    TooDark,
    Saturated,
}

impl Light {
    pub fn of(image: &egui::ColorImage) -> Self {
        let mut levels: Vec<u8> = image.pixels.iter().map(|c| ((u32::from(c.r()) * 54 + u32::from(c.g()) * 183 + u32::from(c.b()) * 19) >> 8) as u8).collect();
        levels.sort_unstable();
        let at = |part: f32| levels.get(((levels.len() as f32 * part) as usize).min(levels.len().saturating_sub(1))).copied().unwrap_or(0);
        if at(0.9) >= 250 {
            Self::Saturated
        } else if at(0.95) < 60 {
            Self::TooDark
        } else {
            Self::Good
        }
    }
}

// ---- frames ----------------------------------------------------------------------------------

/// The frames of the camera, each once, as they arrive.
struct Frames<'a> {
    camera: &'a Camera,
    stage: &'a Stage,
    watch: &'a Watch<'a>,
    last: u64,
}

impl Frames<'_> {
    /// First frame to arrive after `from`.
    fn next(&mut self, from: Instant) -> Result<(Arc<CameraFrame>, Instant), Failure> {
        let mut limit = Instant::now().max(from) + SILENCE;
        loop {
            self.watch.check()?;
            if !self.stage.is_open() {
                return Err(Failure::Cancelled);
            }
            let now = Instant::now();
            if self.camera.sequence() != self.last
                && let Some(frame) = self.camera.latest()
                && frame.sequence != self.last
            {
                self.last = frame.sequence;
                if now >= from {
                    return Ok((frame, now));
                }
                limit = from + SILENCE;
            }
            if now > limit {
                return Err(Failure::Source(t!("calibration.error.camera_lost")));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Asks for an image and gives the time it came on screen.
    fn show(&self, slide: Slide) -> Result<Instant, Failure> {
        self.watch.check()?;
        let number = self.stage.want(slide);
        self.stage.wait_shown(number, DISPLAY).ok_or_else(|| {
            if self.stage.is_open() { Failure::Source(t!("calibration.error.not_shown")) } else { Failure::Cancelled }
        })
    }
}

/// Levels of a few points of a frame, spread over it.
fn points(frame: &CameraFrame) -> Vec<i32> {
    let [w, h] = size(frame);
    // Not a multiple of the width: the points do not stay on the same columns.
    let step = (w * h / POINTS).max(1) | 1;
    (0..w * h).step_by(step).map(|i| i32::from(gray(frame, i))).collect()
}

fn distance(a: &[i32], b: &[i32], lit: &[bool]) -> f64 {
    let kept = a.iter().zip(b).zip(lit).filter(|(_, lit)| **lit);
    let (sum, count) = kept.fold((0i64, 0i64), |(sum, count), ((a, b), _)| (sum + i64::from((a - b).abs()), count + 1));
    sum as f64 / count.max(1) as f64
}

/// What the first black and white images taught.
struct Reaction {
    /// Time from an image on screen to a frame that shows it and nothing else.
    settle: Duration,
    lit: Vec<bool>,
    /// Mean difference between black and white on the lit points.
    contrast: f64,
}

/// Shows black, white, then black again, and looks at the time the camera takes to follow.
fn reaction(frames: &mut Frames) -> Result<Reaction, Failure> {
    let shown = frames.show(Slide::Pattern(Pattern::Black))?;
    let mut reference = points(&frames.next(shown + REACTION)?.0);
    let mut lit = Vec::new();
    let mut contrast = f64::MAX;
    let mut delay = Duration::ZERO;
    let mut period = Duration::ZERO;
    for pattern in [Pattern::White, Pattern::Black] {
        let shown = frames.show(Slide::Pattern(pattern))?;
        let mut seen = Vec::new();
        while shown.elapsed() < REACTION || seen.len() < 3 {
            let (frame, at) = frames.next(shown)?;
            seen.push((points(&frame), at - shown));
        }
        let last = seen[seen.len() - 1].0.clone();
        if last.len() != reference.len() {
            return Err(Refusal::SizeChanged.into());
        }
        if lit.is_empty() {
            lit = last.iter().zip(&reference).map(|(a, b)| a - b >= LIT).collect();
            if lit.iter().filter(|l| **l).count() * 200 < lit.len() {
                return Err(Refusal::NothingSeen.into());
            }
        }
        let change = distance(&last, &reference, &lit);
        contrast = contrast.min(change);
        // The last frame that is not like the final one yet.
        let settled = seen.iter().rposition(|(p, _)| distance(p, &last, &lit) > 0.1 * change + 1.0).map_or(0, |i| i + 1);
        delay = delay.max(seen[settled.min(seen.len() - 1)].1);
        period = period.max((seen[seen.len() - 1].1 - seen[0].1) / (seen.len() as u32 - 1));
        reference = last;
    }
    let settle = (delay.mul_f32(1.25) + 2 * period + Duration::from_millis(20)).min(MAX_SETTLE);
    Ok(Reaction { settle, lit, contrast })
}

/// Projects and reads all the images. Blocking: to be called from a thread of its own, once the
/// projection covers its screen.
pub fn measure(camera: &Camera, stage: &Stage, settings: &PatternSettings, watch: &Watch) -> Result<Measured, Failure> {
    settings.validate()?;
    let mut frames = Frames { camera, stage, watch, last: 0 };
    let Reaction { settle, lit, contrast } = reaction(&mut frames)?;
    log::info!("calibration: camera delay {} ms", settle.as_millis());
    let sequence = settings.sequence();
    let steps = settings.measured_steps();
    let mut decoder: Option<Decoder> = None;
    let mut picture = None;
    let mut before: Vec<i32> = Vec::new();
    for step in steps.clone() {
        let pattern = sequence[step];
        let shown = frames.show(Slide::Pattern(pattern))?;
        let mut from = shown + settle;
        // Every lit point changes between an image and its inverse, unless the stripes are too
        // fine for the camera: the decoder tells that better.
        let must_change = matches!(pattern, Pattern::Columns { bit, inverse: true } | Pattern::Rows { bit, inverse: true } if bit >= 3);
        let mut taken = 0;
        while taken < FRAMES {
            let (frame, at) = frames.next(from)?;
            let now = points(&frame);
            if must_change && now.len() == before.len() && distance(&now, &before, &lit) < 0.25 * contrast {
                if at > shown + settle + RETRY {
                    return Err(Refusal::Interrupted { step: Some(step) }.into());
                }
                from = at;
                continue;
            }
            let [width, height] = size(&frame);
            let decoder = match &mut decoder {
                Some(decoder) => decoder,
                None => decoder.insert(Decoder::new(settings, &DecodeOptions::default(), [width, height])?),
            };
            decoder.push(step, GrayFrame { width, height, pixels: &all_gray(&frame) })?;
            if pattern == Pattern::White && picture.is_none() {
                picture = Some(photo(&frame));
            }
            taken += 1;
            if taken == FRAMES {
                before = now;
            }
        }
        // Never faster than the chosen pace: it is what limits the flashing.
        while shown.elapsed().as_secs_f64() < settings.step_seconds {
            watch.check()?;
            std::thread::sleep(Duration::from_millis(5));
        }
        (watch.progress)((step + 1 - steps.start) as f32 / steps.len() as f32 * 0.95);
    }
    stage.want(Slide::Black);
    let (Some(decoder), Some(photo)) = (decoder, picture) else { return Err(Refusal::InvalidSettings.into()) };
    Ok(Measured { map: decoder.finish()?, photo })
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_video::camera::{PixelFormat, pack_frame};

    #[test]
    fn every_layout_gives_the_same_picture() {
        // The same warm gray, in limited range.
        let (w, h) = (16u32, 16u32);
        let yuyv = pack_frame(PixelFormat::Yuyv, w, h, None, &[126, 118, 126, 138].repeat(128)).unwrap();
        let mut bytes = vec![126; 256];
        bytes.extend([118, 138].repeat(64));
        let nv12 = pack_frame(PixelFormat::Nv12, w, h, None, &bytes).unwrap();
        let [r, g, b] = rgb(&yuyv, 5, 7);
        assert_eq!([r, g, b], rgb(&nv12, 5, 7));
        assert!(r > 135 && b < 115 && g.abs_diff(124) < 6, "{r} {g} {b}");
        assert_eq!((gray(&yuyv, 40), gray(&nv12, 40)), (128, 128));
        assert_eq!(photo(&nv12).rgb.len(), 768);
        assert_eq!(preview(&nv12).size, [16, 16]);
    }

    #[test]
    fn bad_light_is_told() {
        let image = |level: u8, lit: usize| {
            let pixels = (0..1000).map(|i| egui::Color32::from_gray(if i < lit { level } else { 20 })).collect();
            egui::ColorImage::new([100, 10], pixels)
        };
        assert_eq!(Light::of(&image(180, 300)), Light::Good);
        assert_eq!(Light::of(&image(255, 300)), Light::Saturated);
        assert_eq!(Light::of(&image(45, 900)), Light::TooDark);
        assert_eq!(Light::of(&image(0, 0)), Light::TooDark);
    }
}
