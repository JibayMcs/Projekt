//! Camera hand tracking models: MediaPipe Hands (palm detection, then 21 hand landmarks) run
//! on the CPU, in pure Rust, on a worker thread. Used by `channels.hand_tracking`.
//!
//! # Runtime
//!
//! Inference uses [`tract_onnx`] (MIT / Apache-2.0): pure Rust, no system library, embedded in
//! the binary. Pinned to 0.22: 0.23 needs Rust 1.91, above the workspace's `rust-version`.
//! tract runs both models once the palm detector is patched (its two `Resize` nodes gave
//! `sizes` next to an empty `scales` input, which tract reads as "no scaling"; they now give
//! the equivalent `scales`, see `assets/models/README.md`), so candle and wonnx were not needed.
//! Measured (release, one thread, i9-13900HX under load): about 15 ms for the landmark model
//! (tracking mode), 40 ms for the palm detector, which only runs while fewer hands than
//! wanted are tracked. tract's multithreaded matrix products do not speed these small models up.
//!
//! # Models
//!
//! The ONNX conversions of the MediaPipe Hands models (Apache-2.0) published by the OpenCV Zoo
//! (`palm_detection_mediapipe_2023feb`, `handpose_estimation_mediapipe_2023feb`), embedded with
//! `include_bytes!` (about 8 MB). Both take NHWC float RGB in 0..1.
//!
//! - Palm detector: 192 x 192 input (the image letterboxed), 2016 SSD anchors, per anchor a box
//!   (center, size) and 7 palm keypoints (wrist, index / middle / ring / pinky MCPs, two thumb
//!   joints) relative to the anchor, and a score logit. Decoded by [`decode_palms`], merged by
//!   [`weighted_nms`].
//! - Landmark model: 224 x 224 crop of a rotated square region of interest ([`Roi`]), returns
//!   21 landmarks (x, y in crop pixels, z relative to the wrist at the same scale), a hand
//!   presence score and a handedness score (above 0.5: right hand, for a selfie image).
//!
//! # Tracking
//!
//! As in MediaPipe, [`HandPipeline::process`] tracks each hand with the region of interest
//! derived from its landmarks of the previous frame ([`Roi::from_landmarks`]); the palm detector
//! only runs while fewer hands than wanted are tracked. A hand is lost when its presence score
//! falls under the threshold.
//!
//! # Worker
//!
//! [`HandWorker`] owns the models on a dedicated thread. The render thread submits an image only
//! when the worker is idle (otherwise the image is dropped) and takes the latest result without
//! ever waiting.

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use tract_onnx::prelude::*;

use crate::hands::{Hand, HandFrame, Handedness, JOINTS};

/// Palm detector (MediaPipe Hands, OpenCV Zoo ONNX conversion, `Resize` patched for tract).
static PALM_MODEL: &[u8] = include_bytes!("../assets/models/palm_detection_mediapipe_2023feb.onnx");
/// Hand landmark model (MediaPipe Hands, OpenCV Zoo ONNX conversion).
static LANDMARK_MODEL: &[u8] = include_bytes!("../assets/models/handpose_estimation_mediapipe_2023feb.onnx");

/// Side of the palm detector input, pixels.
pub const PALM_INPUT: usize = 192;
/// Side of the landmark model input, pixels.
pub const LANDMARK_INPUT: usize = 224;
/// Number of SSD anchors of the palm detector.
pub const ANCHORS: usize = 2016;
/// Values per anchor in the palm detector output: box (4) and 7 keypoints (14).
const PALM_VALUES: usize = 18;
/// Overlap (IoU) above which two palm detections are merged.
const NMS_THRESHOLD: f32 = 0.3;
/// Overlap (IoU) above which a new detection is taken for an already tracked hand, and above
/// which two tracked hands are the same hand.
const SAME_HAND_IOU: f32 = 0.3;

type V2 = [f32; 2];
type V3 = [f32; 3];

fn normalize_radians(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    a - tau * ((a + std::f32::consts::PI) / tau).floor()
}

// ---------------------------------------------------------------------------------------------
// Image and sampling

/// An RGBA8 image, rows packed (`width * 4` bytes per row), top row first.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>,
}

impl Picture {
    pub fn new(width: usize, height: usize, data: Vec<u8>) -> Self {
        debug_assert_eq!(data.len(), width * height * 4);
        Self { width, height, data }
    }

    /// The image flipped horizontally (selfie view).
    pub fn mirrored(&self) -> Self {
        let row = self.width * 4;
        let mut data = Vec::with_capacity(self.data.len());
        for line in self.data.chunks_exact(row) {
            for px in line.as_chunks::<4>().0.iter().rev() {
                data.extend_from_slice(px);
            }
        }
        Self { width: self.width, height: self.height, data }
    }

    fn texel(&self, x: isize, y: isize) -> [f32; 3] {
        if x < 0 || y < 0 || x >= self.width as isize || y >= self.height as isize {
            return [0.0; 3];
        }
        let i = (y as usize * self.width + x as usize) * 4;
        [f32::from(self.data[i]), f32::from(self.data[i + 1]), f32::from(self.data[i + 2])]
    }

    /// Bilinear RGB (0..255) at `p` in pixel units (pixel centers at `n + 0.5`), black outside.
    fn sample(&self, p: V2) -> [f32; 3] {
        let (x, y) = (p[0] - 0.5, p[1] - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (ix, iy) = (x0 as isize, y0 as isize);
        let a = self.texel(ix, iy);
        let b = self.texel(ix + 1, iy);
        let c = self.texel(ix, iy + 1);
        let d = self.texel(ix + 1, iy + 1);
        let mut out = [0.0; 3];
        for k in 0..3 {
            let top = a[k] + (b[k] - a[k]) * fx;
            let bottom = c[k] + (d[k] - c[k]) * fx;
            out[k] = top + (bottom - top) * fy;
        }
        out
    }
}

/// 2D affine map `p' = [a b c; d e f] p`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Affine(pub [f32; 6]);

impl Affine {
    pub fn apply(&self, p: V2) -> V2 {
        let m = &self.0;
        [m[0] * p[0] + m[1] * p[1] + m[2], m[3] * p[0] + m[4] * p[1] + m[5]]
    }
}

/// Fills `out` (NHWC, `size` x `size` x 3, values 0..1) with the image seen through `to_image`
/// (input pixel to image pixel).
fn fill_input(image: &Picture, to_image: &Affine, size: usize, out: &mut Vec<f32>) {
    out.clear();
    out.reserve(size * size * 3);
    for i in 0..size {
        for j in 0..size {
            let c = image.sample(to_image.apply([j as f32 + 0.5, i as f32 + 0.5]));
            out.extend(c.iter().map(|v| v / 255.0));
        }
    }
}

/// Letterbox of the image into the square palm detector input: input pixel to image pixel.
pub fn letterbox(width: usize, height: usize) -> Affine {
    let scale = PALM_INPUT as f32 / width.max(height).max(1) as f32;
    let pad_x = (PALM_INPUT as f32 - width as f32 * scale) * 0.5;
    let pad_y = (PALM_INPUT as f32 - height as f32 * scale) * 0.5;
    Affine([1.0 / scale, 0.0, -pad_x / scale, 0.0, 1.0 / scale, -pad_y / scale])
}

// ---------------------------------------------------------------------------------------------
// Palm detection

/// A palm found by the detector, in some 2D unit (normalized input, or image pixels).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PalmDetection {
    /// Probability, 0..1.
    pub score: f32,
    pub center: V2,
    /// Width and height of the palm box.
    pub size: V2,
    /// Wrist, index MCP, middle MCP, ring MCP, pinky MCP, thumb CMC, thumb MCP.
    pub keypoints: [V2; 7],
}

impl PalmDetection {
    fn min(&self) -> V2 {
        [self.center[0] - self.size[0] * 0.5, self.center[1] - self.size[1] * 0.5]
    }
    fn max(&self) -> V2 {
        [self.center[0] + self.size[0] * 0.5, self.center[1] + self.size[1] * 0.5]
    }

    /// The detection with every point mapped by `f` (a similarity: sizes are scaled by `scale`).
    fn mapped(&self, f: &Affine, scale: f32) -> Self {
        Self {
            score: self.score,
            center: f.apply(self.center),
            size: [self.size[0] * scale, self.size[1] * scale],
            keypoints: self.keypoints.map(|k| f.apply(k)),
        }
    }
}

/// Intersection over union of two axis-aligned boxes given by min and max corners.
fn box_iou(a_min: V2, a_max: V2, b_min: V2, b_max: V2) -> f32 {
    let w = (a_max[0].min(b_max[0]) - a_min[0].max(b_min[0])).max(0.0);
    let h = (a_max[1].min(b_max[1]) - a_min[1].max(b_min[1])).max(0.0);
    let inter = w * h;
    let area = |min: V2, max: V2| (max[0] - min[0]).max(0.0) * (max[1] - min[1]).max(0.0);
    let union = area(a_min, a_max) + area(b_min, b_max) - inter;
    if union <= 0.0 { 0.0 } else { inter / union }
}

/// Intersection over union of the boxes of two detections.
pub fn iou(a: &PalmDetection, b: &PalmDetection) -> f32 {
    box_iou(a.min(), a.max(), b.min(), b.max())
}

/// SSD anchor centers of the palm detector (MediaPipe `SsdAnchorsCalculator` options of the
/// palm model: 4 layers, strides 8, 16, 16, 16, offset 0.5, fixed size, two anchors per layer
/// and cell; layers of the same stride share their grid). Normalized to the input.
pub fn anchors() -> &'static [V2] {
    static ANCHOR_LIST: OnceLock<Vec<V2>> = OnceLock::new();
    ANCHOR_LIST.get_or_init(|| {
        let strides = [8usize, 16, 16, 16];
        let mut out = Vec::with_capacity(ANCHORS);
        let mut layer = 0;
        while layer < strides.len() {
            let stride = strides[layer];
            let mut per_cell = 0;
            while layer < strides.len() && strides[layer] == stride {
                per_cell += 2;
                layer += 1;
            }
            let cells = PALM_INPUT.div_ceil(stride);
            for y in 0..cells {
                for x in 0..cells {
                    let center = [(x as f32 + 0.5) / cells as f32, (y as f32 + 0.5) / cells as f32];
                    out.extend(std::iter::repeat_n(center, per_cell));
                }
            }
        }
        out
    })
}

/// Decodes the raw outputs of the palm detector (`boxes`: [`ANCHORS`] x 18 values, `scores`:
/// [`ANCHORS`] logits) into the detections scoring at least `threshold`, normalized to the
/// detector input (0..1).
pub fn decode_palms(boxes: &[f32], scores: &[f32], threshold: f32) -> Vec<PalmDetection> {
    let anchors = anchors();
    let n = anchors.len().min(scores.len()).min(boxes.len() / PALM_VALUES);
    let scale = PALM_INPUT as f32;
    let mut out = Vec::new();
    for i in 0..n {
        let score = 1.0 / (1.0 + (-scores[i].clamp(-100.0, 100.0)).exp());
        if score < threshold {
            continue;
        }
        let r = &boxes[i * PALM_VALUES..(i + 1) * PALM_VALUES];
        let a = anchors[i];
        let mut keypoints = [[0.0; 2]; 7];
        for (k, p) in keypoints.iter_mut().enumerate() {
            *p = [r[4 + 2 * k] / scale + a[0], r[5 + 2 * k] / scale + a[1]];
        }
        out.push(PalmDetection { score, center: [r[0] / scale + a[0], r[1] / scale + a[1]], size: [r[2] / scale, r[3] / scale], keypoints });
    }
    out
}

/// Weighted non-maximum suppression (MediaPipe `WEIGHTED`): the best detection absorbs every
/// detection overlapping it by more than `iou_threshold`, its box and keypoints becoming their
/// score-weighted mean. At most `max` detections, best first.
pub fn weighted_nms(mut detections: Vec<PalmDetection>, iou_threshold: f32, max: usize) -> Vec<PalmDetection> {
    detections.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut out = Vec::new();
    while !detections.is_empty() && out.len() < max {
        let best = detections.remove(0);
        let (mut cluster, rest): (Vec<_>, Vec<_>) = detections.into_iter().partition(|d| iou(&best, d) > iou_threshold);
        cluster.push(best);
        detections = rest;
        let total: f32 = cluster.iter().map(|d| d.score).sum();
        if total <= 0.0 {
            out.push(best);
            continue;
        }
        let mut merged = PalmDetection { score: best.score, center: [0.0; 2], size: [0.0; 2], keypoints: [[0.0; 2]; 7] };
        let (mut lo, mut hi) = ([0.0f32; 2], [0.0f32; 2]);
        for d in &cluster {
            let w = d.score / total;
            let (a, b) = (d.min(), d.max());
            for k in 0..2 {
                lo[k] += a[k] * w;
                hi[k] += b[k] * w;
            }
            for (m, p) in merged.keypoints.iter_mut().zip(d.keypoints) {
                m[0] += p[0] * w;
                m[1] += p[1] * w;
            }
        }
        merged.center = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5];
        merged.size = [hi[0] - lo[0], hi[1] - lo[1]];
        out.push(merged);
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Region of interest

/// A rotated square of the image (pixels) cropped for the landmark model. `rotation` is in
/// radians, clockwise on screen (image y goes down): the crop's up direction is the image
/// direction `(sin r, -cos r)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Roi {
    pub center: V2,
    pub size: f32,
    pub rotation: f32,
}

/// Rotation that brings the vector `from -> to` (image pixels) to point up.
fn upright_rotation(from: V2, to: V2) -> f32 {
    normalize_radians(std::f32::consts::FRAC_PI_2 - (-(to[1] - from[1])).atan2(to[0] - from[0]))
}

/// MediaPipe `RectTransformationCalculator`: shift (in units of the rect size, along the
/// rotated axes), scale, then square on the longer side.
fn transform_rect(center: V2, size: V2, rotation: f32, scale: f32, shift_y: f32) -> Roi {
    let (s, c) = rotation.sin_cos();
    let center = [center[0] - size[1] * shift_y * s, center[1] + size[1] * shift_y * c];
    Roi { center, size: size[0].max(size[1]) * scale, rotation }
}

impl Roi {
    /// Region of a palm detection (image pixels): rotated so that the wrist to middle finger
    /// MCP points up, shifted toward the fingers and enlarged to hold the whole hand.
    pub fn from_palm(palm: &PalmDetection) -> Self {
        let rotation = upright_rotation(palm.keypoints[0], palm.keypoints[2]);
        transform_rect(palm.center, palm.size, rotation, 2.6, -0.5)
    }

    /// Region for the next frame from the landmarks of a hand (image pixels): MediaPipe
    /// `HandLandmarksToRectCalculator` on the wrist and the lower joints, enlarged twice.
    pub fn from_landmarks(points: &[V3; JOINTS]) -> Self {
        const PARTIAL: [usize; 12] = [0, 1, 2, 3, 5, 6, 9, 10, 13, 14, 17, 18];
        let p = |i: usize| [points[i][0], points[i][1]];
        let wrist = p(0);
        let mid = |a: V2, b: V2| [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        let toward = mid(mid(p(5), p(13)), p(9));
        let rotation = upright_rotation(wrist, toward);
        let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for &i in &PARTIAL {
            for k in 0..2 {
                lo[k] = lo[k].min(points[i][k]);
                hi[k] = hi[k].max(points[i][k]);
            }
        }
        let axis_center = mid(lo, hi);
        let (s, c) = (-rotation).sin_cos();
        let (mut plo, mut phi) = ([f32::MAX; 2], [f32::MIN; 2]);
        for &i in &PARTIAL {
            let o = [points[i][0] - axis_center[0], points[i][1] - axis_center[1]];
            let q = [o[0] * c - o[1] * s, o[0] * s + o[1] * c];
            for k in 0..2 {
                plo[k] = plo[k].min(q[k]);
                phi[k] = phi[k].max(q[k]);
            }
        }
        let pc = mid(plo, phi);
        let (s, c) = rotation.sin_cos();
        let center = [pc[0] * c - pc[1] * s + axis_center[0], pc[0] * s + pc[1] * c + axis_center[1]];
        transform_rect(center, [phi[0] - plo[0], phi[1] - plo[1]], rotation, 2.0, -0.1)
    }

    /// From a pixel of the `input` x `input` crop to the image.
    #[allow(clippy::wrong_self_convention)]
    pub fn to_image(&self, input: usize) -> Affine {
        let k = self.size / input as f32;
        let (s, c) = self.rotation.sin_cos();
        let h = input as f32 * 0.5;
        // p = center + R * (q - h) * k
        Affine([c * k, -s * k, self.center[0] - (c * h - s * h) * k, s * k, c * k, self.center[1] - (s * h + c * h) * k])
    }

    /// Axis-aligned bounding box of the rotated square (min, max).
    fn bounds(&self) -> (V2, V2) {
        let half = self.size * 0.5 * (self.rotation.cos().abs() + self.rotation.sin().abs());
        ([self.center[0] - half, self.center[1] - half], [self.center[0] + half, self.center[1] + half])
    }

    /// Overlap (IoU of the bounding boxes) with another region.
    pub fn overlap(&self, other: &Roi) -> f32 {
        let (a, b) = self.bounds();
        let (c, d) = other.bounds();
        box_iou(a, b, c, d)
    }
}

// ---------------------------------------------------------------------------------------------
// Models

/// Landmarks of one hand, in image pixels (z: depth relative to the wrist, same scale as x;
/// smaller is nearer the camera).
#[derive(Debug, Clone, PartialEq)]
pub struct HandLandmarks {
    pub points: [V3; JOINTS],
    /// Hand presence score of the landmark model, 0..1.
    pub presence: f32,
    /// Probability of a right hand (for a selfie image), 0..1.
    pub handedness: f32,
}

type Runnable = TypedRunnableModel<TypedModel>;

fn load_model(bytes: &[u8], side: usize) -> TractResult<Runnable> {
    tract_onnx::onnx()
        .model_for_read(&mut std::io::Cursor::new(bytes))?
        .with_input_fact(0, f32::fact([1, side, side, 3]).into())?
        .into_optimized()?
        .into_runnable()
}

/// The two models, loaded and optimized (a few hundred milliseconds: off the render thread).
pub struct HandModels {
    palm: Runnable,
    landmark: Runnable,
    buffer: Vec<f32>,
}

impl HandModels {
    pub fn load() -> Result<Self, String> {
        let palm = load_model(PALM_MODEL, PALM_INPUT).map_err(|e| format!("palm detection: {e}"))?;
        let landmark = load_model(LANDMARK_MODEL, LANDMARK_INPUT).map_err(|e| format!("hand landmarks: {e}"))?;
        Ok(Self { palm, landmark, buffer: Vec::new() })
    }

    /// Palms of the image (image pixels), scoring at least `threshold`, best first.
    pub fn detect_palms(&mut self, image: &Picture, threshold: f32, max: usize) -> Result<Vec<PalmDetection>, String> {
        let to_image = letterbox(image.width, image.height);
        fill_input(image, &to_image, PALM_INPUT, &mut self.buffer);
        let input = Tensor::from_shape(&[1, PALM_INPUT, PALM_INPUT, 3], &self.buffer).map_err(|e| e.to_string())?;
        let out = self.palm.run(tvec!(input.into())).map_err(|e| e.to_string())?;
        if out.len() < 2 {
            return Err(format!("palm detection: {} outputs", out.len()));
        }
        let boxes = out[0].as_slice::<f32>().map_err(|e| e.to_string())?;
        let scores = out[1].as_slice::<f32>().map_err(|e| e.to_string())?;
        let found = weighted_nms(decode_palms(boxes, scores, threshold), NMS_THRESHOLD, max);
        // Normalized input to image pixels.
        let n = PALM_INPUT as f32;
        let m = to_image.0;
        let to_pixels = Affine([m[0] * n, 0.0, m[2], 0.0, m[4] * n, m[5]]);
        Ok(found.iter().map(|d| d.mapped(&to_pixels, m[0] * n)).collect())
    }

    /// Landmarks of the hand in `roi`.
    pub fn landmarks(&mut self, image: &Picture, roi: &Roi) -> Result<HandLandmarks, String> {
        let to_image = roi.to_image(LANDMARK_INPUT);
        fill_input(image, &to_image, LANDMARK_INPUT, &mut self.buffer);
        let input = Tensor::from_shape(&[1, LANDMARK_INPUT, LANDMARK_INPUT, 3], &self.buffer).map_err(|e| e.to_string())?;
        let out = self.landmark.run(tvec!(input.into())).map_err(|e| e.to_string())?;
        // Outputs: screen landmarks (63), presence (1), handedness (1), world landmarks (63).
        let values = |i: usize| out.get(i).and_then(|t| t.as_slice::<f32>().ok()).ok_or_else(|| format!("hand landmarks: output {i} missing"));
        let raw = values(0)?;
        if raw.len() < JOINTS * 3 {
            return Err(format!("hand landmarks: {} values", raw.len()));
        }
        let presence = values(1)?.first().copied().unwrap_or(0.0);
        let handedness = values(2)?.first().copied().unwrap_or(0.5);
        let depth = roi.size / LANDMARK_INPUT as f32;
        let mut points = [[0.0; 3]; JOINTS];
        for (j, p) in points.iter_mut().enumerate() {
            let q = to_image.apply([raw[j * 3], raw[j * 3 + 1]]);
            *p = [q[0], q[1], raw[j * 3 + 2] * depth];
        }
        Ok(HandLandmarks { points, presence: presence.clamp(0.0, 1.0), handedness: handedness.clamp(0.0, 1.0) })
    }
}

// ---------------------------------------------------------------------------------------------
// Tracking

/// Tracking settings (parameters of `channels.hand_tracking`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackingSettings {
    /// 1 or 2.
    pub max_hands: usize,
    pub detection_threshold: f32,
    pub presence_threshold: f32,
}

impl Default for TrackingSettings {
    fn default() -> Self {
        Self { max_hands: 2, detection_threshold: 0.5, presence_threshold: 0.5 }
    }
}

/// While some hands are tracked but fewer than wanted, the palm detector looks for the others
/// on one image out of this many (every image when no hand is tracked).
const SEARCH_INTERVAL: u32 = 4;

/// Palm detection and landmark tracking over successive images.
pub struct HandPipeline {
    models: HandModels,
    tracked: Vec<Roi>,
    /// Images since the palm detector last ran.
    since_search: u32,
    /// The palm detector ran on the latest image.
    pub detected: bool,
}

/// Adds a hand (its landmarks and its region for the next image) unless its presence is too low
/// or it is a hand already found.
fn keep(lm: HandLandmarks, threshold: f32, hands: &mut Vec<(Roi, HandLandmarks)>) {
    if lm.presence < threshold {
        return;
    }
    let next = Roi::from_landmarks(&lm.points);
    if let Some(i) = hands.iter().position(|(r, _)| r.overlap(&next) > SAME_HAND_IOU) {
        // Two regions converged on the same hand: keep the surest.
        if hands[i].1.presence < lm.presence {
            hands[i] = (next, lm);
        }
        return;
    }
    hands.push((next, lm));
}

impl HandPipeline {
    pub fn new(models: HandModels) -> Self {
        Self { models, tracked: Vec::new(), since_search: 0, detected: false }
    }

    /// Hands of `image` (in image pixels), tracked from the previous image.
    pub fn process(&mut self, image: &Picture, s: &TrackingSettings) -> Result<Vec<HandLandmarks>, String> {
        check_picture(image)?;
        let max = s.max_hands.clamp(1, crate::hands::MAX_HANDS);
        let mut hands: Vec<(Roi, HandLandmarks)> = Vec::new();
        for roi in std::mem::take(&mut self.tracked) {
            let lm = self.models.landmarks(image, &roi)?;
            keep(lm, s.presence_threshold, &mut hands);
        }
        hands.truncate(max);
        self.since_search = self.since_search.saturating_add(1);
        self.detected = hands.is_empty() || (hands.len() < max && self.since_search >= SEARCH_INTERVAL);
        if self.detected {
            self.since_search = 0;
            for palm in self.models.detect_palms(image, s.detection_threshold, max)? {
                if hands.len() >= max {
                    break;
                }
                let roi = Roi::from_palm(&palm);
                if hands.iter().any(|(r, _)| r.overlap(&roi) > SAME_HAND_IOU) {
                    continue;
                }
                let lm = self.models.landmarks(image, &roi)?;
                keep(lm, s.presence_threshold, &mut hands);
            }
        }
        hands.truncate(max);
        self.tracked = hands.iter().map(|(r, _)| *r).collect();
        Ok(hands.into_iter().map(|(_, lm)| lm).collect())
    }

    /// Forgets the tracked hands (the next image runs the detector).
    pub fn reset(&mut self) {
        self.tracked.clear();
    }
}

// ---------------------------------------------------------------------------------------------
// Hand space

/// Hand size (wrist to middle finger MCP, in units of the image's longer side) seen at the
/// nearest depth (0), and at the farthest (1).
const NEAR_SIZE: f32 = 0.22;
const FAR_SIZE: f32 = 0.04;

/// A hand of a (selfie) image in the raw unit cube of `crate::hands`: the longer side of the
/// image spans 0..1 (isotropic, centered), y up; z is a rough depth estimated from the size of
/// the hand (near 0 for a large hand), to which the relative depth of each joint is added.
pub fn to_hand(lm: &HandLandmarks, width: usize, height: usize) -> Hand {
    let side = width.max(height).max(1) as f32;
    let (cx, cy) = (width as f32 * 0.5, height as f32 * 0.5);
    let p = &lm.points;
    let d = [p[9][0] - p[0][0], p[9][1] - p[0][1], p[9][2] - p[0][2]];
    let size = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() / side;
    let base = ((NEAR_SIZE - size) / (NEAR_SIZE - FAR_SIZE)).clamp(0.0, 1.0);
    let joints = lm.points.map(|q| [0.5 + (q[0] - cx) / side, 0.5 - (q[1] - cy) / side, base + (q[2] - p[0][2]) / side]);
    let handedness = if lm.handedness >= 0.5 { Handedness::Right } else { Handedness::Left };
    Hand::from_joints(handedness, lm.presence, joints)
}

// ---------------------------------------------------------------------------------------------
// Worker

/// An image to analyze.
pub struct Job {
    pub image: Picture,
    /// The image is a webcam's: flip it for the selfie view before tracking.
    pub mirror: bool,
    pub settings: TrackingSettings,
    /// Capture time, seconds.
    pub timestamp: f64,
}

/// The result of a [`Job`].
#[derive(Debug, Clone)]
pub struct Outcome {
    /// Hands in the raw unit cube (see [`to_hand`]), or the error.
    pub frame: Result<HandFrame, String>,
    /// Time spent on the image (models included).
    pub inference: Duration,
}

/// What the worker does with a job (the real pipeline, or a stand-in in the tests).
pub type Processor = Box<dyn FnMut(Job) -> Outcome + Send>;

/// The real processor: loads the models on its first job (on the worker thread).
pub fn pipeline_processor() -> Processor {
    let mut pipeline: Option<Result<HandPipeline, String>> = None;
    Box::new(move |job: Job| {
        let start = Instant::now();
        let p = pipeline.get_or_insert_with(|| HandModels::load().map(HandPipeline::new));
        let frame = match p.as_mut() {
            Err(e) => Err(projekt_i18n::t!("node.channels.hand_tracking.error.model", e = e)),
            Ok(p) => {
                let image = if job.mirror { job.image.mirrored() } else { job.image };
                match p.process(&image, &job.settings) {
                    Ok(hands) => {
                        let mut f = HandFrame::new(job.timestamp);
                        for h in &hands {
                            f.push(to_hand(h, image.width, image.height));
                        }
                        Ok(f)
                    }
                    Err(e) => {
                        p.reset();
                        Err(projekt_i18n::t!("node.channels.hand_tracking.error.inference", e = e))
                    }
                }
            }
        };
        Outcome { frame, inference: start.elapsed() }
    })
}

/// Checks that the pixel buffer matches the declared size, before any sampling of it.
pub fn check_picture(image: &Picture) -> Result<(), String> {
    let expected = image.width.checked_mul(image.height).and_then(|n| n.checked_mul(4));
    if expected != Some(image.data.len()) {
        return Err(projekt_i18n::t!(
            "node.channels.hand_tracking.error.picture",
            width = image.width,
            height = image.height,
            len = image.data.len()
        ));
    }
    Ok(())
}

/// The outcome of a job whose processor panicked: an error, so that the node reports it.
fn panic_outcome(payload: Box<dyn Any + Send>, started: Instant) -> Outcome {
    let text = payload
        .downcast_ref::<&str>()
        .map(|s| s.to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned());
    let frame = Err(match text {
        Some(text) => projekt_i18n::t!("node.channels.hand_tracking.error.panic", e = text),
        None => projekt_i18n::t!("node.channels.hand_tracking.error.panic_unknown"),
    });
    Outcome { frame, inference: started.elapsed() }
}

/// A thread running a [`Processor`] on the images submitted while it is idle.
pub struct HandWorker {
    jobs: Option<Sender<Job>>,
    results: Receiver<Outcome>,
    busy: Arc<AtomicBool>,
}

impl HandWorker {
    /// Starts the worker with the real models.
    pub fn spawn() -> Result<Self, String> {
        Self::with_processor(pipeline_processor())
    }

    pub fn with_processor(mut processor: Processor) -> Result<Self, String> {
        let (jobs, inbox) = channel::<Job>();
        let (outbox, results) = channel::<Outcome>();
        let busy = Arc::new(AtomicBool::new(false));
        let flag = busy.clone();
        std::thread::Builder::new()
            .name("projekt-hands".into())
            .spawn(move || {
                // Ends when the node drops its sender.
                while let Ok(job) = inbox.recv() {
                    // A panic (in the models, on an unusual image) becomes an error outcome, and
                    // the worker goes on: `busy` is always cleared, so the node never freezes.
                    let started = Instant::now();
                    let outcome = catch_unwind(AssertUnwindSafe(|| processor(job)))
                        .unwrap_or_else(|payload| panic_outcome(payload, started));
                    let gone = outbox.send(outcome).is_err();
                    flag.store(false, Ordering::Release);
                    if gone {
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { jobs: Some(jobs), results, busy })
    }

    /// True while an image is being analyzed.
    pub fn busy(&self) -> bool {
        self.busy.load(Ordering::Acquire)
    }

    /// Hands `job` to the worker if it is idle; false (the image is dropped) when it is busy.
    /// Never waits.
    pub fn submit(&self, job: Job) -> bool {
        let Some(jobs) = &self.jobs else { return false };
        if self.busy.swap(true, Ordering::AcqRel) {
            return false;
        }
        if jobs.send(job).is_err() {
            self.busy.store(false, Ordering::Release);
            return false;
        }
        true
    }

    /// The newest result since the previous call (older ones are dropped). Never waits.
    pub fn latest(&self) -> Option<Outcome> {
        let mut newest = None;
        loop {
            match self.results.try_recv() {
                Ok(o) => newest = Some(o),
                Err(TryRecvError::Empty | TryRecvError::Disconnected) => return newest,
            }
        }
    }
}

impl Drop for HandWorker {
    /// Closes the job queue: the thread ends after its current image, without being waited for.
    fn drop(&mut self) {
        self.jobs.take();
    }
}

// ---------------------------------------------------------------------------------------------
// Tests

#[cfg(test)]
mod tests {
    use super::*;

    /// "Proclaim peace", Patrick Fore (Unsplash), CC0, through Wikimedia Commons: a raised hand
    /// making the V sign, back of the hand to the camera (500 x 333).
    static TEST_IMAGE: &[u8] = include_bytes!("../assets/models/testdata/hand_peace.jpg");

    fn test_picture() -> Picture {
        let img = image::load_from_memory(TEST_IMAGE).expect("test image").to_rgba8();
        Picture::new(img.width() as usize, img.height() as usize, img.into_raw())
    }

    fn dist(a: V3, b: V3) -> f32 {
        ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
    }

    fn detection(score: f32, center: V2, size: f32) -> PalmDetection {
        PalmDetection { score, center, size: [size, size], keypoints: [center; 7] }
    }

    #[test]
    fn hand_tracking_anchors_follow_the_ssd_layout() {
        let a = anchors();
        assert_eq!(a.len(), ANCHORS);
        let close = |p: V2, q: V2| (p[0] - q[0]).abs() < 1e-6 && (p[1] - q[1]).abs() < 1e-6;
        // Stride 8: 24 x 24 cells, two anchors each.
        assert!(close(a[0], [0.5 / 24.0, 0.5 / 24.0]) && close(a[1], a[0]));
        assert!(close(a[2], [1.5 / 24.0, 0.5 / 24.0]));
        assert!(close(a[24 * 2], [0.5 / 24.0, 1.5 / 24.0]));
        assert!(close(a[1151], [23.5 / 24.0, 23.5 / 24.0]));
        // Stride 16: 12 x 12 cells, six anchors each.
        assert!(close(a[1152], [0.5 / 12.0, 0.5 / 12.0]) && close(a[1157], a[1152]));
        assert!(close(a[1158], [1.5 / 12.0, 0.5 / 12.0]));
        assert!(close(a[2015], [11.5 / 12.0, 11.5 / 12.0]));
    }

    #[test]
    fn hand_tracking_decodes_palms_relative_to_their_anchor() {
        let mut boxes = vec![0.0f32; ANCHORS * PALM_VALUES];
        let mut scores = vec![-10.0f32; ANCHORS];
        // Anchor 1152 (center 1/24, 1/24): offset by (+19.2, -9.6) px, box 48 x 96 px.
        let i = 1152;
        scores[i] = 2.0;
        let r = &mut boxes[i * PALM_VALUES..(i + 1) * PALM_VALUES];
        r[..4].copy_from_slice(&[19.2, -9.6, 48.0, 96.0]);
        r[4] = 9.6; // wrist x
        r[5] = 19.2; // wrist y
        let found = decode_palms(&boxes, &scores, 0.5);
        assert_eq!(found.len(), 1);
        let d = found[0];
        assert!((d.score - 1.0 / (1.0 + (-2.0f32).exp())).abs() < 1e-5);
        let a = 0.5 / 12.0;
        assert!((d.center[0] - (a + 0.1)).abs() < 1e-5 && (d.center[1] - (a - 0.05)).abs() < 1e-5, "{d:?}");
        assert!((d.size[0] - 0.25).abs() < 1e-5 && (d.size[1] - 0.5).abs() < 1e-5);
        assert!((d.keypoints[0][0] - (a + 0.05)).abs() < 1e-5 && (d.keypoints[0][1] - (a + 0.1)).abs() < 1e-5);
        assert!((d.keypoints[1][0] - a).abs() < 1e-5, "other keypoints sit on the anchor");
        // Under the threshold: nothing.
        assert!(decode_palms(&boxes, &scores, 0.95).is_empty());
    }

    #[test]
    fn hand_tracking_weighted_nms_merges_overlaps_and_keeps_distinct_palms() {
        let dets = vec![
            detection(0.6, [0.32, 0.3], 0.2),
            detection(0.9, [0.3, 0.3], 0.2),
            detection(0.8, [0.7, 0.7], 0.2),
            detection(0.55, [0.71, 0.7], 0.2),
            detection(0.7, [0.3, 0.8], 0.1),
        ];
        let out = weighted_nms(dets.clone(), NMS_THRESHOLD, 10);
        assert_eq!(out.len(), 3);
        assert_eq!(out[0].score, 0.9, "best first, keeps its score");
        // Weighted mean of 0.3 (0.9) and 0.32 (0.6).
        let x = (0.3 * 0.9 + 0.32 * 0.6) / 1.5;
        assert!((out[0].center[0] - x).abs() < 1e-5, "{:?}", out[0]);
        assert!((out[0].keypoints[0][0] - x).abs() < 1e-5);
        assert_eq!(out[1].score, 0.8);
        assert_eq!(out[2].score, 0.7);
        assert!((out[2].center[0] - 0.3).abs() < 1e-6, "a distinct palm is untouched");
        assert_eq!(weighted_nms(dets, NMS_THRESHOLD, 2).len(), 2, "at most max");
        assert!(weighted_nms(Vec::new(), NMS_THRESHOLD, 2).is_empty());
        assert!((iou(&detection(1.0, [0.0, 0.0], 2.0), &detection(1.0, [1.0, 0.0], 2.0)) - 1.0 / 3.0).abs() < 1e-5);
    }

    #[test]
    fn hand_tracking_roi_math() {
        // A palm pointing up: no rotation, shifted up by half its height, 2.6 times larger.
        let mut palm = detection(0.9, [100.0, 100.0], 40.0);
        palm.keypoints[0] = [100.0, 120.0];
        palm.keypoints[2] = [100.0, 80.0];
        let roi = Roi::from_palm(&palm);
        assert!(roi.rotation.abs() < 1e-5, "{roi:?}");
        assert!((roi.center[0] - 100.0).abs() < 1e-4 && (roi.center[1] - 80.0).abs() < 1e-4, "{roi:?}");
        assert!((roi.size - 104.0).abs() < 1e-3);
        // Pointing right: a quarter turn, shifted toward the fingers (right).
        palm.keypoints[2] = [140.0, 120.0];
        let roi = Roi::from_palm(&palm);
        assert!((roi.rotation - std::f32::consts::FRAC_PI_2).abs() < 1e-5, "{roi:?}");
        assert!((roi.center[0] - 120.0).abs() < 1e-3 && (roi.center[1] - 100.0).abs() < 1e-3, "{roi:?}");
        // The crop's up direction is the fingers' direction, its center the region's center.
        let m = roi.to_image(LANDMARK_INPUT);
        let c = m.apply([112.0, 112.0]);
        assert!((c[0] - roi.center[0]).abs() < 1e-3 && (c[1] - roi.center[1]).abs() < 1e-3);
        let top = m.apply([112.0, 0.0]);
        assert!(top[0] > roi.center[0] + roi.size * 0.49 && (top[1] - roi.center[1]).abs() < 1e-3, "{top:?}");
        // Pointing down-left: wrapped into -pi..pi.
        palm.keypoints[2] = [60.0, 160.0];
        let r = Roi::from_palm(&palm).rotation;
        assert!((r.abs() - 0.75 * std::f32::consts::PI).abs() < 1e-4, "{r}");

        // From landmarks: an upright synthetic hand gives almost no rotation (its middle finger
        // leans a little) and a region holding every joint, centered a bit above the palm.
        let hand = crate::hands::demo::hand(Handedness::Right, [0.5, 0.5, 0.5], &Default::default());
        let points = hand.joints.map(|j| [j[0] * 640.0, (1.0 - j[1]) * 640.0, 0.0]);
        let roi = Roi::from_landmarks(&points);
        assert!(roi.rotation.abs() < 0.1, "{roi:?}");
        for p in &points {
            assert!((p[0] - roi.center[0]).abs() < roi.size * 0.5 && (p[1] - roi.center[1]).abs() < roi.size * 0.5, "{p:?} outside {roi:?}");
        }
        assert!(roi.center[1] < (1.0 - hand.palm[1]) * 640.0, "above the palm: {roi:?}");
        // The same hand rotated by 90 degrees clockwise on screen gives a quarter turn.
        let turned = points.map(|p| [640.0 - p[1], p[0], 0.0]);
        let r = Roi::from_landmarks(&turned).rotation;
        assert!((r - roi.rotation - std::f32::consts::FRAC_PI_2).abs() < 1e-4, "{r}");
        // Overlap of regions.
        assert!((roi.overlap(&roi) - 1.0).abs() < 1e-5);
        let far = Roi { center: [roi.center[0] + 10.0 * roi.size, roi.center[1]], ..roi };
        assert_eq!(roi.overlap(&far), 0.0);
    }

    #[test]
    fn hand_tracking_letterbox_and_mirror() {
        let m = letterbox(640, 320);
        let top_left = m.apply([0.0, 48.0]);
        assert!(top_left[0].abs() < 1e-3 && top_left[1].abs() < 1e-3, "{top_left:?}");
        let bottom_right = m.apply([192.0, 144.0]);
        assert!((bottom_right[0] - 640.0).abs() < 1e-3 && (bottom_right[1] - 320.0).abs() < 1e-3);
        let p = Picture::new(2, 1, vec![1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(p.mirrored().data, vec![5, 6, 7, 8, 1, 2, 3, 4]);
        assert_eq!(p.sample([0.5, 0.5]), [1.0, 2.0, 3.0]);
        assert_eq!(p.sample([1.0, 0.5]), [3.0, 4.0, 5.0]);
        assert_eq!(p.sample([-5.0, 0.5]), [0.0; 3]);
    }

    #[test]
    fn hand_tracking_raw_cube_mapping() {
        let mut points = [[0.0f32; 3]; JOINTS];
        for (j, p) in points.iter_mut().enumerate() {
            *p = [320.0, 180.0 - j as f32, 0.0];
        }
        points[9] = [320.0, 180.0 - 0.1 * 640.0, 0.0];
        let lm = HandLandmarks { points, presence: 0.9, handedness: 0.8 };
        let h = to_hand(&lm, 640, 360);
        assert_eq!(h.handedness, Handedness::Right);
        assert!((h.joints[0][0] - 0.5).abs() < 1e-5 && (h.joints[0][1] - 0.5).abs() < 1e-5);
        assert!((h.joints[9][1] - 0.6).abs() < 1e-5, "y up, longer side spans 1: {:?}", h.joints[9]);
        assert!(h.joints[0][2] > 0.5 && h.joints[0][2] < 0.8, "mid depth for a mid sized hand: {}", h.joints[0][2]);
        let left = to_hand(&HandLandmarks { handedness: 0.2, ..lm }, 640, 360);
        assert_eq!(left.handedness, Handedness::Left);
    }

    #[test]
    fn hand_tracking_worker_never_blocks() {
        use std::sync::mpsc::sync_channel;
        // A processor that waits for a go signal: the worker stays busy meanwhile.
        let (go, gate) = sync_channel::<()>(0);
        let processor: Processor = Box::new(move |job: Job| {
            let _ = gate.recv();
            Outcome { frame: Ok(HandFrame::new(job.timestamp)), inference: Duration::from_millis(1) }
        });
        let worker = HandWorker::with_processor(processor).unwrap();
        let job = |t: f64| Job { image: Picture::new(1, 1, vec![0; 4]), mirror: false, settings: TrackingSettings::default(), timestamp: t };
        // No frame submitted: polling returns at once, many times.
        let start = Instant::now();
        for _ in 0..1000 {
            assert!(worker.latest().is_none());
        }
        assert!(!worker.busy());
        assert!(worker.submit(job(1.0)));
        assert!(worker.busy());
        // Busy: further images are dropped at once, results polled without waiting.
        for i in 0..100 {
            assert!(!worker.submit(job(2.0 + f64::from(i))));
            assert!(worker.latest().is_none());
        }
        assert!(start.elapsed() < Duration::from_secs(1), "polling must not wait: {:?}", start.elapsed());
        go.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let outcome = loop {
            if let Some(o) = worker.latest() {
                break o;
            }
            assert!(Instant::now() < deadline, "no result");
            std::thread::yield_now();
        };
        assert_eq!(outcome.frame.unwrap().timestamp, 1.0, "the first image, not a dropped one");
        let deadline = Instant::now() + Duration::from_secs(10);
        while worker.busy() {
            assert!(Instant::now() < deadline, "still busy");
            std::thread::yield_now();
        }
        assert!(worker.submit(job(3.0)), "idle again");
        // Dropping the worker while it is busy does not wait for it.
        let start = Instant::now();
        drop(worker);
        assert!(start.elapsed() < Duration::from_millis(500));
        drop(go);
    }

    #[test]
    fn hand_tracking_worker_reports_a_panic_and_recovers() {
        // The first image makes the processor panic; the second one is analyzed normally.
        let mut calls = 0;
        let processor: Processor = Box::new(move |job: Job| {
            calls += 1;
            if calls == 1 {
                panic!("unusual image");
            }
            Outcome { frame: Ok(HandFrame::new(job.timestamp)), inference: Duration::from_millis(1) }
        });
        let worker = HandWorker::with_processor(processor).unwrap();
        let job = |t: f64| Job { image: Picture::new(1, 1, vec![0; 4]), mirror: false, settings: TrackingSettings::default(), timestamp: t };
        assert!(worker.submit(job(1.0)));
        let deadline = Instant::now() + Duration::from_secs(10);
        let outcome = loop {
            if let Some(o) = worker.latest() {
                break o;
            }
            assert!(Instant::now() < deadline, "no outcome after the panic");
            std::thread::yield_now();
        };
        let error = outcome.frame.expect_err("the panic is an error");
        assert!(error.contains("unusual image"), "{error}");
        while worker.busy() {
            assert!(Instant::now() < deadline, "busy after the panic");
            std::thread::yield_now();
        }
        assert!(worker.submit(job(2.0)), "idle again after the panic");
        let recovered = loop {
            if let Some(o) = worker.latest() {
                break o;
            }
            assert!(Instant::now() < deadline, "no result after recovery");
            std::thread::yield_now();
        };
        assert_eq!(recovered.frame.unwrap().timestamp, 2.0);
    }

    #[test]
    fn hand_tracking_short_picture_buffer_is_an_error() {
        assert!(check_picture(&Picture::new(2, 2, vec![0; 16])).is_ok());
        let short = Picture { width: 2, height: 2, data: vec![0; 15] };
        assert!(check_picture(&short).is_err(), "15 bytes for 2x2 RGBA");
        let huge = Picture { width: usize::MAX, height: 2, data: Vec::new() };
        assert!(check_picture(&huge).is_err(), "the size does not overflow");
    }

    #[test]
    fn hand_tracking_models_load() {
        let mut models = HandModels::load().expect("models");
        // A black image: no palm, and the landmark model says no hand.
        let black = Picture::new(64, 48, vec![0; 64 * 48 * 4]);
        assert!(models.detect_palms(&black, 0.5, 2).unwrap().is_empty());
        let lm = models.landmarks(&black, &Roi { center: [32.0, 24.0], size: 40.0, rotation: 0.0 }).unwrap();
        assert!(lm.presence < 0.5, "{}", lm.presence);
    }

    #[test]
    fn hand_tracking_finds_21_landmarks_on_a_photo() {
        let image = test_picture();
        let mut pipeline = HandPipeline::new(HandModels::load().expect("models"));
        let settings = TrackingSettings::default();
        let hands = pipeline.process(&image, &settings).expect("inference");
        assert!(pipeline.detected, "the first image runs the detector");
        assert_eq!(hands.len(), 1, "one hand in the photo");
        let h = &hands[0];
        assert!(h.presence > 0.8, "presence {}", h.presence);
        let p = &h.points;
        assert_eq!(p.len(), 21);
        // The hand is in the upper middle of the image (about x 200..300, y 55..200).
        for (j, q) in p.iter().enumerate() {
            assert!(q[0] > 170.0 && q[0] < 330.0 && q[1] > 30.0 && q[1] < 240.0, "joint {j} at {q:?}");
        }
        // Raised hand: the wrist is below the knuckles, the V fingers point up.
        assert!(p[0][1] > p[9][1] + 20.0, "wrist {:?} middle MCP {:?}", p[0], p[9]);
        assert!(p[8][1] < p[5][1] - 30.0 && p[12][1] < p[9][1] - 30.0, "index and middle extended");
        // Ring and pinky folded (seen from the back of the hand): their tips stay near the palm,
        // unlike the V fingers.
        let size = dist(p[0], p[9]);
        assert!(dist(p[8], p[0]) > 1.6 * size && dist(p[12], p[0]) > 1.6 * size, "V tips far from the wrist");
        assert!(dist(p[16], p[0]) < dist(p[12], p[0]) * 0.75, "ring folded");
        assert!(dist(p[20], p[0]) < dist(p[12], p[0]) * 0.75, "pinky folded");
        // As a hand: the V fingers straight, the ring and pinky curled.
        let hand = to_hand(h, image.width, image.height);
        let m = crate::hands::measure(&hand);
        assert!(m.curl[1] < 0.2 && m.curl[2] < 0.2, "{m:?}");
        assert!(m.curl[3] > 0.35 && m.curl[4] > 0.35, "{m:?}");

        // Next image: tracked from the landmarks, the detector waits (one hand of two is tracked).
        let again = pipeline.process(&image, &settings).expect("tracking");
        assert!(!pipeline.detected, "a tracked hand does not need the detector");
        assert_eq!(again.len(), 1);
        assert!(dist(again[0].points[0], p[0]) < 10.0 && dist(again[0].points[12], p[12]) < 10.0, "stable");
        // One hand wanted: tracking only, image after image.
        let one = TrackingSettings { max_hands: 1, ..settings };
        for _ in 0..SEARCH_INTERVAL {
            assert_eq!(pipeline.process(&image, &one).expect("tracking").len(), 1);
            assert!(!pipeline.detected);
        }
    }
}
