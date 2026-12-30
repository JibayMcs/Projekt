//! Depth cameras without any vendor driver (docs/dev/td/profondeur.md).
//!
//! - [`DepthSource`] is what a source implements: depth images in meters, an optional color
//!   image registered to them, pinhole intrinsics and a timestamp. No real sensor is supported:
//!   the two sources are [`Simulated`] (an animated scene) and [`RecordingSource`] (a file).
//!   A driver added later only has to implement the trait.
//! - [`DepthStream`] runs a source on a dedicated thread; the render thread takes the last
//!   frame without ever waiting.
//! - [`RecordingWriter`] / [`write_recording`] write the recording format.
//!
//! Camera space: x to the right, y down, z forward (meters), as sensor SDKs report it. Pixel
//! coordinates are continuous: pixel `(i, j)` covers `[i, i + 1) x [j, j + 1)`, so its center
//! is at `(i + 0.5, j + 0.5)` and a centered optical axis is at `(width / 2, height / 2)`.

use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, TryLockError};
use std::time::{Duration, Instant};

/// Largest width or height of a depth image.
pub const MAX_SIDE: u32 = 2048;
/// Largest number of frames of a recording (55 minutes at 30 frames per second).
pub const MAX_FRAMES: u32 = 100_000;
/// First bytes of a recording.
pub const MAGIC: [u8; 8] = *b"PJDEPTH\0";
/// Version of the recording format written here.
pub const VERSION: u32 = 1;
const HEADER_BYTES: u64 = 44;
/// The frame records carry an RGB color image.
const FLAG_COLOR: u32 = 1;
/// Delay before a source that failed is opened again.
const RETRY: Duration = Duration::from_secs(1);

/// Pinhole parameters of a depth image, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Intrinsics {
    pub fx: f32,
    pub fy: f32,
    /// Optical center.
    pub cx: f32,
    pub cy: f32,
}

impl Intrinsics {
    /// Square pixels, centered optical axis, horizontal field of view in degrees.
    pub fn from_horizontal_fov(width: u32, height: u32, degrees: f32) -> Self {
        let f = width as f32 * 0.5 / (degrees.to_radians() * 0.5).tan();
        Self { fx: f, fy: f, cx: width as f32 * 0.5, cy: height as f32 * 0.5 }
    }

    /// Camera space point seen at pixel coordinates `(u, v)` at depth `z` meters.
    pub fn deproject(&self, u: f32, v: f32, z: f32) -> [f32; 3] {
        [(u - self.cx) / self.fx * z, (v - self.cy) / self.fy * z, z]
    }

    /// Pixel coordinates of a camera space point, `None` behind the camera.
    pub fn project(&self, p: [f32; 3]) -> Option<[f32; 2]> {
        (p[2] > 0.0).then(|| [p[0] / p[2] * self.fx + self.cx, p[1] / p[2] * self.fy + self.cy])
    }

    fn is_valid(&self) -> bool {
        [self.fx, self.fy, self.cx, self.cy].iter().all(|v| v.is_finite()) && self.fx > 0.0 && self.fy > 0.0
    }
}

/// One depth image.
#[derive(Debug, Clone, PartialEq)]
pub struct DepthFrame {
    pub width: u32,
    pub height: u32,
    /// Meters, row by row from the top; 0 (or anything not positive) where nothing was measured.
    pub depth: Vec<f32>,
    /// RGBA8 image registered to the depth image (same size), if the source has one.
    pub color: Option<Vec<u8>>,
    pub intrinsics: Intrinsics,
    /// Seconds, on the clock of the source.
    pub timestamp: f64,
}

impl DepthFrame {
    fn pixels(&self) -> usize {
        self.width as usize * self.height as usize
    }

    /// Checks the sizes and the intrinsics: a frame that passes can be read without checks.
    pub fn validate(&self) -> Result<(), String> {
        check_size(self.width, self.height)?;
        if self.depth.len() != self.pixels() || self.color.as_ref().is_some_and(|c| c.len() != self.pixels() * 4) {
            return Err(projekt_i18n::t!("depth.error.frame_size", width = self.width, height = self.height));
        }
        if !self.intrinsics.is_valid() {
            return Err(projekt_i18n::t!("depth.error.intrinsics"));
        }
        Ok(())
    }
}

fn check_size(width: u32, height: u32) -> Result<(), String> {
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(projekt_i18n::t!("depth.error.size", width = width, height = height, max = MAX_SIDE));
    }
    Ok(())
}

/// A depth camera, real or not. It lives on the thread of its [`DepthStream`] (on the render
/// thread only for an offline export, where waiting is fine).
pub trait DepthSource: Send + 'static {
    /// Frames per second the source aims at.
    fn frame_rate(&self) -> f32;

    /// The next frame, or `None` when there is nothing new. `clock` is the project time in
    /// seconds: a replayable source returns the frame shown at that instant; a driver of a
    /// real device ignores it and may block, but not more than about 100 ms so that the stream
    /// can stop. An error (device unplugged, unreadable file) makes the stream open the source
    /// again a little later.
    fn next_frame(&mut self, clock: f64) -> Result<Option<DepthFrame>, String>;
}

// ---------------------------------------------------------------------------------------------
// Stream

/// State of a stream.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum DepthStatus {
    #[default]
    Opening,
    Running,
    Failed(String),
}

/// What the render thread reads from a stream.
#[derive(Debug, Clone, Default)]
pub struct DepthSnapshot {
    pub status: DepthStatus,
    pub frame: Option<Arc<DepthFrame>>,
    /// Number of `frame`, from 1.
    pub sequence: u64,
    /// Frames per second received.
    pub fps: f32,
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    /// Project time, `f64` bits.
    clock: AtomicU64,
    state: Mutex<DepthSnapshot>,
}

impl Shared {
    fn update(&self, f: impl FnOnce(&mut DepthSnapshot)) {
        f(&mut self.state.lock().unwrap_or_else(std::sync::PoisonError::into_inner));
    }

    /// Sleeps `duration` in small steps, so that a stop is noticed quickly.
    fn pause(&self, duration: Duration) {
        let start = Instant::now();
        while !self.stop.load(Ordering::Relaxed) && start.elapsed() < duration {
            std::thread::sleep(Duration::from_millis(5).min(duration));
        }
    }
}

/// A source read on a dedicated thread. Dropping it asks the thread to stop without waiting.
pub struct DepthStream {
    shared: Arc<Shared>,
    last: DepthSnapshot,
}

impl DepthStream {
    /// Starts the thread; `open` runs on it (and again after each failure).
    pub fn spawn(open: impl Fn() -> Result<Box<dyn DepthSource>, String> + Send + 'static) -> Self {
        let shared = Arc::new(Shared::default());
        let thread_shared = shared.clone();
        let spawned = std::thread::Builder::new().name("projekt-depth".into()).spawn(move || run(&thread_shared, open));
        if spawned.is_err() {
            shared.update(|s| s.status = DepthStatus::Failed(projekt_i18n::t!("depth.error.thread")));
        }
        Self { shared, last: DepthSnapshot::default() }
    }

    /// Latest state, without waiting: if the thread is publishing right now, the previous one.
    pub fn snapshot(&mut self, clock: f64) -> DepthSnapshot {
        self.shared.clock.store(clock.to_bits(), Ordering::Relaxed);
        match self.shared.state.try_lock() {
            Ok(s) => self.last = s.clone(),
            Err(TryLockError::Poisoned(p)) => self.last = p.into_inner().clone(),
            Err(TryLockError::WouldBlock) => {}
        }
        self.last.clone()
    }
}

impl Drop for DepthStream {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

fn run(shared: &Shared, open: impl Fn() -> Result<Box<dyn DepthSource>, String>) {
    let mut source: Option<Box<dyn DepthSource>> = None;
    let mut sequence = 0;
    // Frames counted since `since`, for the measured rate.
    let (mut count, mut since) = (0u32, Instant::now());
    let fail = |e: String| {
        shared.update(|s| {
            s.status = DepthStatus::Failed(e);
            s.fps = 0.0;
        });
        shared.pause(RETRY);
    };
    while !shared.stop.load(Ordering::Relaxed) {
        let Some(current) = source.as_mut() else {
            match open() {
                Ok(s) => source = Some(s),
                Err(e) => fail(e),
            }
            continue;
        };
        let clock = f64::from_bits(shared.clock.load(Ordering::Relaxed));
        let next = current.next_frame(clock).and_then(|f| f.map(|f| f.validate().map(|()| f)).transpose());
        match next {
            Ok(Some(frame)) => {
                sequence += 1;
                count += 1;
                shared.update(|s| {
                    s.status = DepthStatus::Running;
                    s.frame = Some(Arc::new(frame));
                    s.sequence = sequence;
                });
            }
            Ok(None) => shared.pause(Duration::from_millis(3)),
            Err(e) => {
                source = None;
                fail(e);
            }
        }
        let elapsed = since.elapsed();
        if elapsed >= Duration::from_secs(1) {
            let fps = count as f32 / elapsed.as_secs_f32();
            shared.update(|s| s.fps = fps);
            (count, since) = (0, Instant::now());
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Simulated source

/// Animated scene seen by a camera 1.1 m above a floor: a wall at 3.5 m and a rounded
/// silhouette that walks and waves its arms in front of it, with the holes a structured light
/// sensor would leave (a shadow along one side of the silhouette, a few speckles). A pure
/// function of the frame number: the same instant always gives the same frame.
#[derive(Default)]
pub struct Simulated {
    last: Option<u64>,
}

impl Simulated {
    pub const WIDTH: u32 = 320;
    pub const HEIGHT: u32 = 240;
    pub const RATE: f32 = 30.0;
    /// Horizontal field of view, degrees.
    pub const FOV: f32 = 60.0;
    const WALL: f32 = 3.5;
    const FLOOR: f32 = 1.1;
    /// Width in pixels of the shadow of the silhouette.
    const SHADOW: f32 = 6.0;

    pub fn intrinsics() -> Intrinsics {
        Intrinsics::from_horizontal_fov(Self::WIDTH, Self::HEIGHT, Self::FOV)
    }

    /// Frame number `index` (at [`Self::RATE`] per second).
    pub fn frame(index: u64) -> DepthFrame {
        let t = index as f64 / f64::from(Self::RATE);
        let k = Self::intrinsics();
        let body = Body::at(t as f32);
        let n = (Self::WIDTH * Self::HEIGHT) as usize;
        let mut depth = Vec::with_capacity(n);
        let mut color = Vec::with_capacity(n * 4);
        for y in 0..Self::HEIGHT {
            for x in 0..Self::WIDTH {
                let [dx, dy, _] = k.deproject(x as f32 + 0.5, y as f32 + 0.5, 1.0);
                let (z, rgb) = match body.hit(dx, dy) {
                    Some((z, bulge)) => (z, [230.0, 140.0, 90.0].map(|c| c * (0.55 + 0.45 * bulge))),
                    None => {
                        let floor = if dy > 0.0 { Self::FLOOR / dy } else { f32::INFINITY };
                        let z = floor.min(Self::WALL);
                        let (a, b) = if floor < Self::WALL { (dx * z, z) } else { (dx * z, dy * z) };
                        let dark = ((a * 2.0).floor() + (b * 2.0).floor()) as i64 & 1 == 1;
                        let base: [f32; 3] = if floor < Self::WALL { [120.0, 95.0, 75.0] } else { [150.0, 160.0, 175.0] };
                        let shadowed = body.hit(dx + Self::SHADOW / k.fx, dy).is_some();
                        (if shadowed { 0.0 } else { z }, base.map(|c| if dark { c * 0.75 } else { c }))
                    }
                };
                let seed = (u64::from(y) << 40) | (u64::from(x) << 20) | (index % (1 << 20));
                let speckle = hash(seed).is_multiple_of(997);
                depth.push(if speckle { 0.0 } else { z });
                color.extend(rgb.map(|c| c as u8));
                color.push(255);
            }
        }
        DepthFrame { width: Self::WIDTH, height: Self::HEIGHT, depth, color: Some(color), intrinsics: k, timestamp: t }
    }
}

/// SplitMix64 step: a well spread value for each seed.
fn hash(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// The silhouette: capsules (end, end, radius) in the plane `z`, in camera space meters.
struct Body {
    z: f32,
    parts: [([f32; 2], [f32; 2], f32); 6],
}

impl Body {
    fn at(t: f32) -> Self {
        let x = 0.5 * (t * 0.8).sin();
        let left = 0.35 * (t * 2.0).sin();
        let right = 0.35 * (t * 1.6 + 2.0).sin();
        Self {
            z: 1.8 + 0.25 * (t * 0.5).sin(),
            parts: [
                ([x, -0.45], [x, -0.45], 0.13),
                ([x, -0.18], [x, 0.25], 0.17),
                ([x - 0.15, -0.2], [x - 0.52, -0.15 - left], 0.055),
                ([x + 0.15, -0.2], [x + 0.52, -0.15 - right], 0.055),
                ([x - 0.09, 0.35], [x - 0.15, 1.05], 0.075),
                ([x + 0.09, 0.35], [x + 0.15, 1.05], 0.075),
            ],
        }
    }

    /// Depth and relative bulge (0 at the edge, 1 at the middle of a part) hit by the ray
    /// `(dx, dy, 1)`.
    fn hit(&self, dx: f32, dy: f32) -> Option<(f32, f32)> {
        let p = [dx * self.z, dy * self.z];
        let mut best: Option<(f32, f32)> = None;
        for (a, b, r) in self.parts {
            let ab = [b[0] - a[0], b[1] - a[1]];
            let ap = [p[0] - a[0], p[1] - a[1]];
            let len = ab[0] * ab[0] + ab[1] * ab[1];
            let h = if len > 0.0 { ((ap[0] * ab[0] + ap[1] * ab[1]) / len).clamp(0.0, 1.0) } else { 0.0 };
            let d2 = (ap[0] - ab[0] * h).powi(2) + (ap[1] - ab[1] * h).powi(2);
            if d2 >= r * r {
                continue;
            }
            let height = (r * r - d2).sqrt();
            if best.is_none_or(|(z, _)| self.z - height < z) {
                best = Some((self.z - height, height / r));
            }
        }
        best
    }
}

impl DepthSource for Simulated {
    fn frame_rate(&self) -> f32 {
        Self::RATE
    }

    fn next_frame(&mut self, clock: f64) -> Result<Option<DepthFrame>, String> {
        // The margin keeps an instant that is exactly a frame on that frame.
        let index = (clock.max(0.0) * f64::from(Self::RATE) + 1e-6) as u64;
        if self.last == Some(index) {
            return Ok(None);
        }
        self.last = Some(index);
        Ok(Some(Self::frame(index)))
    }
}

// ---------------------------------------------------------------------------------------------
// Recording
//
// Version 1, little endian:
//   header (44 bytes): magic "PJDEPTH\0", u32 version, u32 width, u32 height, u32 flags
//   (bit 0: color), f32 fx, fy, cx, cy, u32 frame count;
//   then `frame count` records of the same size: f64 timestamp (seconds from the first frame,
//   not decreasing), width * height u16 depths in millimeters (0: not measured), and with
//   flag 1 width * height RGB8 colors.

fn record_bytes(width: u32, height: u32, color: bool) -> u64 {
    8 + u64::from(width) * u64::from(height) * if color { 5 } else { 2 }
}

/// Writes a recording frame by frame (tests, future drivers). The frame count is written by
/// [`RecordingWriter::finish`]: a file left unfinished is rejected when read.
pub struct RecordingWriter<W: Write + Seek> {
    out: W,
    width: u32,
    height: u32,
    intrinsics: Intrinsics,
    color: bool,
    count: u32,
    first: f64,
    last: f64,
}

impl<W: Write + Seek> RecordingWriter<W> {
    /// Writes the header; size, intrinsics and presence of color are those of `first`, which
    /// is not written (give it to [`RecordingWriter::push`]).
    pub fn new(mut out: W, first: &DepthFrame) -> Result<Self, String> {
        first.validate()?;
        let color = first.color.is_some();
        let k = first.intrinsics;
        let mut header = Vec::with_capacity(HEADER_BYTES as usize);
        header.extend_from_slice(&MAGIC);
        for v in [VERSION, first.width, first.height, if color { FLAG_COLOR } else { 0 }] {
            header.extend_from_slice(&v.to_le_bytes());
        }
        for v in [k.fx, k.fy, k.cx, k.cy] {
            header.extend_from_slice(&v.to_le_bytes());
        }
        header.extend_from_slice(&0u32.to_le_bytes());
        out.write_all(&header).map_err(write_error)?;
        Ok(Self { out, width: first.width, height: first.height, intrinsics: k, color, count: 0, first: first.timestamp, last: 0.0 })
    }

    /// Appends a frame of the same size and intrinsics, not older than the previous one.
    pub fn push(&mut self, frame: &DepthFrame) -> Result<(), String> {
        frame.validate()?;
        if (frame.width, frame.height, frame.color.is_some()) != (self.width, self.height, self.color) || frame.intrinsics != self.intrinsics {
            return Err(projekt_i18n::t!("depth.error.frame_differs"));
        }
        let time = frame.timestamp - self.first;
        if !time.is_finite() || time < self.last {
            return Err(projekt_i18n::t!("depth.error.timestamps"));
        }
        if self.count >= MAX_FRAMES {
            return Err(projekt_i18n::t!("depth.error.frame_count", count = self.count + 1, max = MAX_FRAMES));
        }
        let mut record = Vec::with_capacity(record_bytes(self.width, self.height, self.color) as usize);
        record.extend_from_slice(&time.to_le_bytes());
        for &z in &frame.depth {
            let mm = (z * 1000.0).round();
            // Not measured, or beyond what millimeters on 16 bits can hold.
            let mm = if mm > 0.0 && mm <= f32::from(u16::MAX) { mm as u16 } else { 0 };
            record.extend_from_slice(&mm.to_le_bytes());
        }
        if let Some(color) = &frame.color {
            for rgba in color.as_chunks::<4>().0 {
                record.extend_from_slice(&rgba[..3]);
            }
        }
        self.out.write_all(&record).map_err(write_error)?;
        self.count += 1;
        self.last = time;
        Ok(())
    }

    /// Writes the frame count and flushes.
    pub fn finish(mut self) -> Result<W, String> {
        self.out.seek(SeekFrom::Start(HEADER_BYTES - 4)).map_err(write_error)?;
        self.out.write_all(&self.count.to_le_bytes()).map_err(write_error)?;
        self.out.seek(SeekFrom::End(0)).map_err(write_error)?;
        self.out.flush().map_err(write_error)?;
        Ok(self.out)
    }
}

fn write_error(e: std::io::Error) -> String {
    projekt_i18n::t!("depth.error.write", e = e)
}

fn read_error(e: std::io::Error) -> String {
    projekt_i18n::t!("depth.error.read", e = e)
}

/// Writes all the `frames` to a recording file.
pub fn write_recording(path: &Path, frames: &[DepthFrame]) -> Result<(), String> {
    let first = frames.first().ok_or_else(|| projekt_i18n::t!("depth.error.empty"))?;
    let file = File::create(path).map_err(write_error)?;
    let mut writer = RecordingWriter::new(BufWriter::new(file), first)?;
    for f in frames {
        writer.push(f)?;
    }
    writer.finish().map(drop)
}

/// A recording open for reading. Opening it checks the header against the length of the file
/// before allocating anything from it; the images are then read one at a time.
pub struct Recording {
    file: File,
    width: u32,
    height: u32,
    intrinsics: Intrinsics,
    color: bool,
    timestamps: Vec<f64>,
}

impl Recording {
    pub fn open(path: &Path) -> Result<Self, String> {
        let mut file = File::open(path).map_err(read_error)?;
        let length = file.metadata().map_err(read_error)?.len();
        let mut header = [0u8; HEADER_BYTES as usize];
        if length < HEADER_BYTES {
            return Err(projekt_i18n::t!("depth.error.not_recording"));
        }
        file.read_exact(&mut header).map_err(read_error)?;
        if header[..8] != MAGIC {
            return Err(projekt_i18n::t!("depth.error.not_recording"));
        }
        let word = |at: usize| u32::from_le_bytes([header[at], header[at + 1], header[at + 2], header[at + 3]]);
        let real = |at: usize| f32::from_bits(word(at));
        let version = word(8);
        if version != VERSION {
            return Err(projekt_i18n::t!("depth.error.version", version = version, supported = VERSION));
        }
        let (width, height, flags) = (word(12), word(16), word(20));
        check_size(width, height)?;
        if flags & !FLAG_COLOR != 0 {
            return Err(projekt_i18n::t!("depth.error.flags", flags = flags));
        }
        let intrinsics = Intrinsics { fx: real(24), fy: real(28), cx: real(32), cy: real(36) };
        if !intrinsics.is_valid() {
            return Err(projekt_i18n::t!("depth.error.intrinsics"));
        }
        let count = word(40);
        if count == 0 {
            return Err(projekt_i18n::t!("depth.error.empty"));
        }
        if count > MAX_FRAMES {
            return Err(projekt_i18n::t!("depth.error.frame_count", count = count, max = MAX_FRAMES));
        }
        let color = flags & FLAG_COLOR != 0;
        let record = record_bytes(width, height, color);
        // No overflow: both factors are bounded above.
        let expected = HEADER_BYTES + u64::from(count) * record;
        if length != expected {
            return Err(projekt_i18n::t!("depth.error.length", expected = expected, length = length));
        }
        let mut timestamps = Vec::with_capacity(count as usize);
        for i in 0..count {
            let mut t = [0u8; 8];
            file.seek(SeekFrom::Start(HEADER_BYTES + u64::from(i) * record)).map_err(read_error)?;
            file.read_exact(&mut t).map_err(read_error)?;
            let t = f64::from_le_bytes(t);
            if !t.is_finite() || t < timestamps.last().copied().unwrap_or(0.0) {
                return Err(projekt_i18n::t!("depth.error.timestamps"));
            }
            timestamps.push(t);
        }
        Ok(Self { file, width, height, intrinsics, color, timestamps })
    }

    pub fn len(&self) -> usize {
        self.timestamps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.timestamps.is_empty()
    }

    /// Mean interval between two frames (a thirtieth of a second when it cannot be told).
    fn interval(&self) -> f64 {
        let last = self.timestamps.last().copied().unwrap_or(0.0);
        if last > 0.0 { last / (self.len() - 1).max(1) as f64 } else { 1.0 / 30.0 }
    }

    /// Length of one loop, seconds: the last frame lasts one interval.
    pub fn duration(&self) -> f64 {
        self.timestamps.last().copied().unwrap_or(0.0) + self.interval()
    }

    /// Number of the frame shown at `time`, the recording looping.
    pub fn index_at(&self, time: f64) -> usize {
        let t = time.max(0.0).rem_euclid(self.duration()) + 1e-6;
        self.timestamps.partition_point(|&s| s <= t).saturating_sub(1)
    }

    /// Reads frame `index`.
    pub fn read(&mut self, index: usize) -> Result<DepthFrame, String> {
        let timestamp = *self.timestamps.get(index).ok_or_else(|| projekt_i18n::t!("depth.error.empty"))?;
        let record = record_bytes(self.width, self.height, self.color);
        let mut data = vec![0u8; record as usize - 8];
        self.file.seek(SeekFrom::Start(HEADER_BYTES + index as u64 * record + 8)).map_err(read_error)?;
        self.file.read_exact(&mut data).map_err(read_error)?;
        let (depth, color) = data.split_at(self.width as usize * self.height as usize * 2);
        let depth = depth.as_chunks::<2>().0.iter().map(|&b| f32::from(u16::from_le_bytes(b)) / 1000.0).collect();
        let color = self.color.then(|| color.as_chunks::<3>().0.iter().flat_map(|c| [c[0], c[1], c[2], 255]).collect());
        Ok(DepthFrame { width: self.width, height: self.height, depth, color, intrinsics: self.intrinsics, timestamp })
    }
}

/// A recording played in a loop at the project time.
pub struct RecordingSource {
    recording: Recording,
    last: Option<usize>,
}

impl RecordingSource {
    pub fn open(path: &Path) -> Result<Self, String> {
        Ok(Self { recording: Recording::open(path)?, last: None })
    }
}

impl DepthSource for RecordingSource {
    fn frame_rate(&self) -> f32 {
        (1.0 / self.recording.interval()) as f32
    }

    fn next_frame(&mut self, clock: f64) -> Result<Option<DepthFrame>, String> {
        let index = self.recording.index_at(clock);
        if self.last == Some(index) {
            return Ok(None);
        }
        let frame = self.recording.read(index)?;
        self.last = Some(index);
        Ok(Some(frame))
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("projekt-depth-{}-{name}.pjdepth", std::process::id()))
    }

    fn small(timestamp: f64, color: bool) -> DepthFrame {
        DepthFrame {
            width: 4,
            height: 3,
            depth: (0..12).map(|i| i as f32 * 0.25).collect(),
            color: color.then(|| (0..12).flat_map(|i| [i * 20, i, 255 - i, 255]).collect()),
            intrinsics: Intrinsics { fx: 3.5, fy: 3.0, cx: 2.0, cy: 1.5 },
            timestamp,
        }
    }

    #[test]
    fn projection_and_deprojection_are_inverses() {
        let k = Intrinsics { fx: 525.0, fy: 510.0, cx: 319.5, cy: 241.0 };
        for (u, v, z) in [(0.5, 0.5, 0.4), (319.5, 241.0, 2.0), (639.5, 479.5, 7.5)] {
            let p = k.deproject(u, v, z);
            let [pu, pv] = k.project(p).unwrap();
            assert!((pu - u).abs() < 1e-3 && (pv - v).abs() < 1e-3 && p[2] == z, "{p:?}");
        }
        assert_eq!(k.deproject(319.5, 241.0, 3.0), [0.0, 0.0, 3.0]);
        assert_eq!(k.project([0.0, 0.0, -1.0]), None);
        let wide = Intrinsics::from_horizontal_fov(200, 100, 90.0);
        assert!((wide.deproject(200.0, 50.0, 1.0)[0] - 1.0).abs() < 1e-5);
    }

    #[test]
    fn recording_round_trip() {
        for color in [false, true] {
            let path = temp(&format!("round-{color}"));
            let frames = [small(10.0, color), small(10.5, color), small(11.0, color)];
            write_recording(&path, &frames).unwrap();
            let mut r = Recording::open(&path).unwrap();
            assert_eq!(r.len(), 3);
            assert_eq!(r.duration(), 1.5);
            for (i, f) in frames.iter().enumerate() {
                assert_eq!(r.read(i).unwrap(), DepthFrame { timestamp: f.timestamp - 10.0, ..f.clone() });
            }
            // Looping playback.
            assert_eq!([0.0, 0.49, 0.5, 1.49, 1.5, 2.0].map(|t| r.index_at(t)), [0, 0, 1, 2, 0, 1]);
            std::fs::remove_file(path).unwrap();
        }
    }

    #[test]
    fn damaged_files_give_errors() {
        let path = temp("damaged");
        write_recording(&path, &[small(0.0, true), small(1.0, true)]).unwrap();
        let good = std::fs::read(&path).unwrap();
        let open = |bytes: &[u8]| {
            std::fs::write(&path, bytes).unwrap();
            Recording::open(&path).map(|r| r.len())
        };
        assert_eq!(open(&good), Ok(2));
        // Truncated anywhere, or followed by garbage.
        for n in [0, 7, 43, 44, 60, good.len() - 1] {
            assert!(open(&good[..n]).is_err(), "truncated to {n}");
        }
        assert!(open(&[good.clone(), vec![0]].concat()).is_err());
        // Each header word replaced by an absurd value.
        for at in [0usize, 8, 12, 16, 20, 24, 28, 40] {
            for value in [u32::MAX, 0x7FFF_FFFF] {
                let mut bad = good.clone();
                bad[at..at + 4].copy_from_slice(&value.to_le_bytes());
                assert!(open(&bad).is_err(), "offset {at} value {value:#x}");
            }
        }
        // Timestamps going back.
        let mut bad = good.clone();
        bad[44..52].copy_from_slice(&5.0f64.to_le_bytes());
        assert!(open(&bad).is_err());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn writer_rejects_frames_that_differ() {
        let first = small(0.0, false);
        let mut w = RecordingWriter::new(std::io::Cursor::new(Vec::new()), &first).unwrap();
        w.push(&first).unwrap();
        assert!(w.push(&small(1.0, true)).is_err());
        assert!(w.push(&small(-1.0, false)).is_err());
        assert!(w.push(&DepthFrame { depth: vec![1.0], ..small(1.0, false) }).is_err());
    }

    #[test]
    fn simulation_is_deterministic_and_plausible() {
        let a = Simulated::frame(42);
        assert_eq!(a, Simulated::frame(42));
        assert_ne!(a.depth, Simulated::frame(60).depth);
        a.validate().unwrap();
        let holes = a.depth.iter().filter(|z| **z == 0.0).count();
        let near = a.depth.iter().filter(|z| **z > 0.0 && **z < 2.2).count();
        assert!(holes > 100 && near > 2000, "holes {holes}, near {near}");
        assert!(a.depth.iter().all(|z| *z >= 0.0 && *z <= 3.5));
        let mut s = Simulated::default();
        assert_eq!(s.next_frame(1.4).unwrap(), Some(a));
        assert_eq!(s.next_frame(1.41).unwrap(), None);
    }

    #[test]
    fn stream_publishes_frames_and_errors() {
        let wait = |s: &mut DepthStream, done: fn(&DepthSnapshot) -> bool| {
            let start = Instant::now();
            loop {
                let snapshot = s.snapshot(0.0);
                if done(&snapshot) {
                    return snapshot;
                }
                assert!(start.elapsed() < Duration::from_secs(5), "{snapshot:?}");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let mut s = DepthStream::spawn(|| Ok(Box::new(Simulated::default())));
        let got = wait(&mut s, |s| s.frame.is_some());
        assert_eq!((got.status, got.sequence), (DepthStatus::Running, 1));
        let mut s = DepthStream::spawn(|| Err("no device".into()));
        wait(&mut s, |s| s.status == DepthStatus::Failed("no device".into()));
    }
}
