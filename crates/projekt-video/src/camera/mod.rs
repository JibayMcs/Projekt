//! Live capture from cameras and HDMI capture cards (UVC): V4L2 on Linux, Media Foundation
//! on Windows (see docs/camera.md).
//!
//! - [`Camera::open`] starts a dedicated capture thread and returns at once: the render thread
//!   never waits for a device. It reads the last frame with [`Camera::latest`] (no queue: a
//!   late frame is replaced by the next one).
//! - The capture thread looks the device up by name, picks the mode closest to the request
//!   ([`choose`]), streams, and reconnects by itself when the device is unplugged and plugged
//!   back ([`CameraStatus`]).
//! - YUYV and NV12 frames are handed over as they are (rows packed): the conversion to RGB is
//!   done by a shader in the engine. MJPEG frames are decoded to RGBA on the capture thread.
//! - [`device_list`] gives the known devices and their formats without blocking (a watcher
//!   thread refreshes it). Virtual devices ([`add_virtual_device`]) feed the same path without
//!   hardware, for the tests; [`set_hardware_enabled`] hides the real devices.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::YuvMatrix;

#[cfg(target_os = "linux")]
mod v4l2;
#[cfg(windows)]
mod media_foundation;

/// Pixel format offered by a device.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PixelFormat {
    /// Packed 4:2:2, Y0 U Y1 V (V4L2 `YUYV`, Media Foundation `YUY2`).
    Yuyv,
    /// 4:2:0, Y plane then interleaved UV plane.
    Nv12,
    /// Motion JPEG: one JPEG image per frame.
    Mjpeg,
}

impl PixelFormat {
    pub const ALL: [PixelFormat; 3] = [PixelFormat::Yuyv, PixelFormat::Nv12, PixelFormat::Mjpeg];

    /// Name written in the `format` parameter and shown in lists.
    pub fn name(self) -> &'static str {
        match self {
            PixelFormat::Yuyv => "YUYV",
            PixelFormat::Nv12 => "NV12",
            PixelFormat::Mjpeg => "MJPEG",
        }
    }

    /// Reads a format name (case ignored, usual aliases accepted).
    pub fn parse(s: &str) -> Option<Self> {
        match s.to_ascii_lowercase().as_str() {
            "yuyv" | "yuy2" | "yuv422" | "yuyv422" => Some(PixelFormat::Yuyv),
            "nv12" => Some(PixelFormat::Nv12),
            "mjpeg" | "mjpg" | "jpeg" | "jpg" => Some(PixelFormat::Mjpeg),
            _ => None,
        }
    }

    /// Format of a FourCC code (V4L2 pixel format, or Data1 of a Media Foundation subtype).
    pub fn from_fourcc(code: u32) -> Option<Self> {
        match &code.to_le_bytes() {
            b"YUYV" | b"YUY2" => Some(PixelFormat::Yuyv),
            b"NV12" => Some(PixelFormat::Nv12),
            b"MJPG" | b"JPEG" => Some(PixelFormat::Mjpeg),
            _ => None,
        }
    }

    /// Order of preference between two equivalent modes: uncompressed first (no decoding).
    fn rank(self) -> u8 {
        match self {
            PixelFormat::Yuyv => 0,
            PixelFormat::Nv12 => 1,
            PixelFormat::Mjpeg => 2,
        }
    }
}

/// FourCC code of four ASCII characters.
pub const fn fourcc(code: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*code)
}

/// One pixel format and size offered by a device, with its frame rates.
#[derive(Clone, Debug, PartialEq)]
pub struct FormatOption {
    pub format: PixelFormat,
    pub width: u32,
    pub height: u32,
    /// Frame rates (frames per second), highest first. Empty if the device does not say.
    pub rates: Vec<f32>,
}

/// A capture mode: format, size and frame rate (0: the device's default rate).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mode {
    pub format: PixelFormat,
    pub width: u32,
    pub height: u32,
    pub fps: f32,
}

impl Mode {
    /// Text of the mode, as written in the `format` parameter: `1920x1080@60 MJPEG`
    /// (read back by [`FormatRequest::parse`]).
    pub fn text(&self) -> String {
        if self.fps > 0.0 {
            format!("{}x{}@{} {}", self.width, self.height, rate_text(self.fps), self.format.name())
        } else {
            format!("{}x{} {}", self.width, self.height, self.format.name())
        }
    }
}

/// Frame rate without useless decimals: `30`, `29.97`, `7.5`.
pub fn rate_text(fps: f32) -> String {
    let s = format!("{fps:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// A capture device and its formats.
#[derive(Clone, Debug, PartialEq)]
pub struct DeviceInfo {
    /// Name shown and written in the `device` parameter (made unique: `Camera (2)`).
    pub name: String,
    /// System identifier: `/dev/videoN` on Linux, symbolic link on Windows, `virtual:<name>`.
    pub id: String,
    pub formats: Vec<FormatOption>,
}

impl DeviceInfo {
    /// Every mode of the device (each format, size and rate), in list order.
    pub fn modes(&self) -> Vec<Mode> {
        let mut modes = Vec::new();
        for f in &self.formats {
            if f.rates.is_empty() {
                modes.push(Mode { format: f.format, width: f.width, height: f.height, fps: 0.0 });
            }
            for r in &f.rates {
                modes.push(Mode { format: f.format, width: f.width, height: f.height, fps: *r });
            }
        }
        modes
    }
}

/// Mode requested in the `format` parameter. Every part is optional: `""` or `auto` (the
/// device's best mode), `1280x720`, `@30`, `1920x1080@60`, `MJPEG`, `1920x1080@30 NV12`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FormatRequest {
    pub size: Option<(u32, u32)>,
    pub fps: Option<f32>,
    pub format: Option<PixelFormat>,
}

impl FormatRequest {
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut r = FormatRequest::default();
        let invalid = || projekt_i18n::t!("camera.error.format_text", text = text.trim());
        for token in text.split(|c: char| c.is_whitespace() || c == ',').filter(|t| !t.is_empty()) {
            if token.eq_ignore_ascii_case("auto") {
                continue;
            }
            if let Some(f) = PixelFormat::parse(token) {
                r.format = Some(f);
                continue;
            }
            let (size, rate) = match token.split_once('@') {
                Some((s, f)) => (s, Some(f)),
                None => (token, None),
            };
            if let Some(f) = rate {
                let f = f.trim_end_matches("fps");
                let v: f32 = f.parse().map_err(|_| invalid())?;
                if !(v > 0.0 && v <= 1000.0) {
                    return Err(invalid());
                }
                r.fps = Some(v);
            }
            if !size.is_empty() {
                let (w, h) = size.split_once(['x', 'X']).ok_or_else(invalid)?;
                let (w, h): (u32, u32) = (w.parse().map_err(|_| invalid())?, h.parse().map_err(|_| invalid())?);
                if w == 0 || h == 0 || w > 16384 || h > 16384 {
                    return Err(invalid());
                }
                r.size = Some((w, h));
            }
        }
        Ok(r)
    }
}

/// Picks the mode of `options` closest to the request: nearest size (largest without a requested
/// size, among the modes of at least 25 frames per second if there are some), then nearest rate
/// (highest without a requested rate), then uncompressed before MJPEG. `None` if no option has the
/// requested pixel format.
pub fn choose(options: &[FormatOption], request: &FormatRequest) -> Option<Mode> {
    // Sort key, lowest first: size, choppiness, area, rate, format.
    type Key = (u64, u8, u64, u64, u8);
    let mut best: Option<(Key, Mode)> = None;
    for o in options.iter().filter(|o| request.format.is_none_or(|f| f == o.format)) {
        let rates: Vec<f32> = if o.rates.is_empty() { vec![0.0] } else { o.rates.clone() };
        for fps in rates {
            let area = u64::from(o.width) * u64::from(o.height);
            let size_cost = request.size.map_or(0, |(w, h)| u64::from(o.width.abs_diff(w)) + u64::from(o.height.abs_diff(h)));
            let choppy = u8::from(request.size.is_none() && request.fps.is_none() && fps > 0.0 && fps < 24.5);
            let area_cost = if request.size.is_none() { u64::MAX - area } else { 0 };
            let fps_cost = match request.fps {
                Some(f) => ((fps - f).abs() * 1000.0) as u64,
                None => u64::MAX - (fps * 1000.0) as u64,
            };
            let key = (size_cost, choppy, area_cost, fps_cost, o.format.rank());
            if best.as_ref().is_none_or(|(k, _)| key < *k) {
                best = Some((key, Mode { format: o.format, width: o.width, height: o.height, fps }));
            }
        }
    }
    best.map(|(_, m)| m)
}

/// Device designated by the `device` parameter: empty for the first one, otherwise the exact
/// name, then the first name that starts with it (case ignored).
pub fn find_device<'a>(devices: &'a [DeviceInfo], wanted: &str) -> Option<&'a DeviceInfo> {
    let wanted = wanted.trim();
    if wanted.is_empty() {
        return devices.first();
    }
    let lower = wanted.to_lowercase();
    devices
        .iter()
        .find(|d| d.name == wanted)
        .or_else(|| devices.iter().find(|d| d.name.to_lowercase() == lower))
        .or_else(|| devices.iter().find(|d| d.name.to_lowercase().starts_with(&lower)))
}

/// Gives each device a unique name: the second `Camera` becomes `Camera (2)`.
pub(crate) fn unique_names(devices: &mut [DeviceInfo]) {
    let mut seen: Vec<String> = Vec::new();
    for d in devices.iter_mut() {
        let base = d.name.clone();
        let mut n = 1;
        while seen.contains(&d.name) {
            n += 1;
            d.name = format!("{base} ({n})");
        }
        seen.push(d.name.clone());
    }
}

/// Sorts and deduplicates frame rates, highest first.
pub(crate) fn order_rates(rates: &mut Vec<f32>) {
    rates.retain(|r| r.is_finite() && *r > 0.0);
    rates.sort_by(|a, b| b.total_cmp(a));
    rates.dedup_by(|a, b| (*a - *b).abs() < 0.01);
}

/// Layout of the pixels of a [`CameraFrame`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrameLayout {
    /// `width * 2` bytes per row (Y0 U Y1 V), `width` even.
    Yuyv,
    /// Y plane (`width * height`) then UV plane (`width * height / 2`), `width` and `height` even.
    Nv12,
    /// 4 bytes per pixel, R G B A.
    Rgba,
}

/// A captured frame, rows packed (no padding).
#[derive(Clone, Debug)]
pub struct CameraFrame {
    pub layout: FrameLayout,
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
    /// Matrix and range announced by the driver (`None`: unknown, see [`default_matrix`]).
    pub matrix: Option<YuvMatrix>,
    pub full_range: Option<bool>,
    /// Number of the frame since the opening (starts at 1).
    pub sequence: u64,
}

/// Usual matrix of a YUV camera stream that does not announce one: BT.601 below 720 lines,
/// BT.709 from 720 lines (HD webcams and HDMI capture cards).
pub fn default_matrix(height: u32) -> YuvMatrix {
    if height >= 720 { YuvMatrix::Bt709 } else { YuvMatrix::Bt601 }
}

/// Builds a frame from the bytes given by a device: removes the row padding (`stride` bytes
/// per row, `None` if packed) of YUYV and NV12, decodes MJPEG to RGBA.
pub fn pack_frame(format: PixelFormat, width: u32, height: u32, stride: Option<usize>, bytes: &[u8]) -> Result<CameraFrame, String> {
    let (w, h) = (width as usize, height as usize);
    let frame = |layout, width, height, data| CameraFrame {
        layout,
        width,
        height,
        data,
        matrix: None,
        full_range: None,
        sequence: 0,
    };
    let incomplete = || projekt_i18n::t!("camera.error.incomplete_frame", got = bytes.len(), width = width, height = height);
    match format {
        PixelFormat::Yuyv => {
            let (row, rows) = (w * 2, h);
            let data = unpad(bytes, row, rows, stride).ok_or_else(incomplete)?;
            Ok(frame(FrameLayout::Yuyv, width & !1, height, crop_yuyv(data, w, h)))
        }
        PixelFormat::Nv12 => {
            let (row, rows) = (w, h + h / 2);
            let data = unpad(bytes, row, rows, stride).ok_or_else(incomplete)?;
            Ok(frame(FrameLayout::Nv12, width, height, data))
        }
        PixelFormat::Mjpeg => {
            let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg)
                .map_err(|e| projekt_i18n::t!("camera.error.mjpeg", e = e))?
                .to_rgba8();
            let (iw, ih) = img.dimensions();
            let mut f = frame(FrameLayout::Rgba, iw, ih, img.into_raw());
            // A decoded JPEG is full range RGB.
            f.full_range = Some(true);
            Ok(f)
        }
    }
}

/// Packs `rows` rows of `row` bytes read every `stride` bytes (the last one may be short of its
/// padding). `None` if the buffer is too short.
fn unpad(bytes: &[u8], row: usize, rows: usize, stride: Option<usize>) -> Option<Vec<u8>> {
    let stride = stride.unwrap_or(row).max(row);
    if rows == 0 || bytes.len() < stride * (rows - 1) + row {
        return None;
    }
    if stride == row {
        return Some(bytes[..row * rows].to_vec());
    }
    let mut out = Vec::with_capacity(row * rows);
    for r in 0..rows {
        out.extend_from_slice(&bytes[r * stride..r * stride + row]);
    }
    Some(out)
}

/// YUYV of odd width: drops the last column (a YUYV pair covers two pixels).
fn crop_yuyv(data: Vec<u8>, w: usize, h: usize) -> Vec<u8> {
    if w.is_multiple_of(2) {
        return data;
    }
    let (row, kept) = (w * 2, (w & !1) * 2);
    let mut out = Vec::with_capacity(kept * h);
    for r in 0..h {
        out.extend_from_slice(&data[r * row..r * row + kept]);
    }
    out
}

/// Reference conversion to RGBA on the CPU, the same as the engine's shader (nearest chroma
/// sample, values rounded). Used by the tests to check the shader.
pub fn to_rgba(frame: &CameraFrame, matrix: YuvMatrix, full_range: bool) -> Vec<u8> {
    let (w, h) = (frame.width as usize, frame.height as usize);
    let (kr, kb) = matrix.coefficients();
    let convert = |y: u8, u: u8, v: u8| -> [u8; 4] {
        let (mut y, mut cb, mut cr) = (f32::from(y) / 255.0, f32::from(u) / 255.0 - 128.0 / 255.0, f32::from(v) / 255.0 - 128.0 / 255.0);
        if !full_range {
            y = (y - 16.0 / 255.0) * (255.0 / 219.0);
            cb *= 255.0 / 224.0;
            cr *= 255.0 / 224.0;
        }
        let kg = 1.0 - kr - kb;
        let r = y + 2.0 * (1.0 - kr) * cr;
        let b = y + 2.0 * (1.0 - kb) * cb;
        let g = (y - kr * r - kb * b) / kg;
        let q = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        [q(r), q(g), q(b), 255]
    };
    let mut out = Vec::with_capacity(w * h * 4);
    for py in 0..h {
        for px in 0..w {
            let p = match frame.layout {
                FrameLayout::Rgba => {
                    let i = (py * w + px) * 4;
                    [frame.data[i], frame.data[i + 1], frame.data[i + 2], frame.data[i + 3]]
                }
                FrameLayout::Yuyv => {
                    let i = py * w * 2 + (px & !1) * 2;
                    let y = frame.data[i + if px % 2 == 0 { 0 } else { 2 }];
                    convert(y, frame.data[i + 1], frame.data[i + 3])
                }
                FrameLayout::Nv12 => {
                    let y = frame.data[py * w + px];
                    let uv = w * h + (py / 2) * w + (px & !1);
                    convert(y, frame.data[uv], frame.data[uv + 1])
                }
            };
            out.extend_from_slice(&p);
        }
    }
    out
}

/// State of a [`Camera`].
#[derive(Clone, Debug, PartialEq)]
pub enum CameraStatus {
    /// Looking for the device and opening it.
    Opening,
    /// Streaming from `device` in `mode`.
    Running { device: String, mode: Mode },
    /// No device of this name (or no device at all): retried every second.
    Missing,
    /// The device exists but could not be opened or does not offer the requested format
    /// (message for the user): retried every two seconds.
    Failed(String),
    /// The stream stopped (device unplugged): the capture thread looks for it again.
    Lost(String),
}

/// Stream opened by a backend.
pub(crate) trait Stream {
    /// Mode actually applied (the driver may adjust the size or the rate).
    fn mode(&self) -> Mode;
    /// Next frame, waiting at most about 200 ms: `Ok(None)` if nothing came, `Err` if the
    /// device is lost.
    fn next_frame(&mut self) -> Result<Option<CameraFrame>, String>;
}

struct Shared {
    latest: Mutex<Option<Arc<CameraFrame>>>,
    status: Mutex<CameraStatus>,
    stop: AtomicBool,
    finished: AtomicBool,
    /// Frames received per second (bits of an f32), measured on one-second windows.
    fps: AtomicU32,
    sequence: AtomicU64,
}

/// A device opened on a dedicated capture thread (see the module).
pub struct Camera {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Camera {
    /// Opens the device named `device` (empty: the first one) in the mode closest to `request`.
    /// Returns at once; the capture thread first waits (two seconds at most) for `previous` to
    /// release the device.
    pub fn open(device: String, request: FormatRequest, previous: Option<Camera>) -> Camera {
        let shared = Arc::new(Shared {
            latest: Mutex::new(None),
            status: Mutex::new(CameraStatus::Opening),
            stop: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            fps: AtomicU32::new(0),
            sequence: AtomicU64::new(0),
        });
        let previous = previous.map(|mut p| {
            p.shared.stop.store(true, Ordering::Relaxed);
            p.thread.take();
            p.shared.clone()
        });
        let s = shared.clone();
        let thread = std::thread::Builder::new()
            .name("projekt-camera".into())
            .spawn(move || {
                if let Some(p) = previous {
                    let start = Instant::now();
                    while !p.finished.load(Ordering::Relaxed) && start.elapsed() < Duration::from_secs(2) {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
                capture(&s, &device, &request);
                s.finished.store(true, Ordering::Relaxed);
            })
            .ok();
        if thread.is_none() {
            *shared.status.lock().unwrap() = CameraStatus::Failed(projekt_i18n::t!("camera.error.thread"));
            shared.finished.store(true, Ordering::Relaxed);
        }
        Camera { shared, thread }
    }

    /// Last captured frame, without waiting (`None` if the capture thread holds the lock or if
    /// nothing came yet).
    pub fn latest(&self) -> Option<Arc<CameraFrame>> {
        self.shared.latest.try_lock().ok().and_then(|l| l.clone())
    }

    /// Number of the last captured frame (0: none yet).
    pub fn sequence(&self) -> u64 {
        self.shared.sequence.load(Ordering::Relaxed)
    }

    pub fn status(&self) -> CameraStatus {
        self.shared.status.lock().map(|s| s.clone()).unwrap_or(CameraStatus::Opening)
    }

    /// Frames received per second over the last second.
    pub fn fps(&self) -> f32 {
        f32::from_bits(self.shared.fps.load(Ordering::Relaxed))
    }
}

impl Drop for Camera {
    /// Asks the capture thread to stop, without waiting for it (it releases the device within
    /// one frame).
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.thread.take();
    }
}

/// Sleeps `d` in small steps; false if the stop was requested.
fn pause(shared: &Shared, d: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < d {
        if shared.stop.load(Ordering::Relaxed) {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    !shared.stop.load(Ordering::Relaxed)
}

fn set_status(shared: &Shared, status: CameraStatus) {
    if let Ok(mut s) = shared.status.lock() {
        *s = status;
    }
}

/// Body of the capture thread: find, open, stream, reconnect.
fn capture(shared: &Shared, wanted: &str, request: &FormatRequest) {
    while !shared.stop.load(Ordering::Relaxed) {
        let devices = scan(false);
        let Some(found) = find_device(&devices, wanted) else {
            set_status(shared, CameraStatus::Missing);
            shared.fps.store(0, Ordering::Relaxed);
            if !pause(shared, Duration::from_secs(1)) {
                return;
            }
            continue;
        };
        let info = with_formats(found.clone());
        let opened = match choose(&info.formats, request) {
            Some(mode) => open_stream(&info, mode),
            None => Err(not_offered(&info, request)),
        };
        let mut stream = match opened {
            Ok(s) => s,
            Err(e) => {
                set_status(shared, CameraStatus::Failed(e));
                if !pause(shared, Duration::from_secs(2)) {
                    return;
                }
                continue;
            }
        };
        set_status(shared, CameraStatus::Running { device: info.name.clone(), mode: stream.mode() });
        let (mut window, mut count) = (Instant::now(), 0u32);
        loop {
            if shared.stop.load(Ordering::Relaxed) {
                return;
            }
            match stream.next_frame() {
                Ok(Some(mut f)) => {
                    f.sequence = shared.sequence.load(Ordering::Relaxed) + 1;
                    let sequence = f.sequence;
                    if let Ok(mut l) = shared.latest.lock() {
                        *l = Some(Arc::new(f));
                    }
                    shared.sequence.store(sequence, Ordering::Relaxed);
                    count += 1;
                }
                Ok(None) => {}
                Err(e) => {
                    shared.fps.store(0, Ordering::Relaxed);
                    set_status(shared, CameraStatus::Lost(e));
                    break;
                }
            }
            let elapsed = window.elapsed().as_secs_f32();
            if elapsed >= 1.0 {
                shared.fps.store((count as f32 / elapsed).to_bits(), Ordering::Relaxed);
                (window, count) = (Instant::now(), 0);
            }
        }
        drop(stream);
        if !pause(shared, Duration::from_millis(500)) {
            return;
        }
    }
}

fn not_offered(info: &DeviceInfo, request: &FormatRequest) -> String {
    let offered: Vec<&str> = PixelFormat::ALL
        .iter()
        .filter(|f| info.formats.iter().any(|o| o.format == **f))
        .map(|f| f.name())
        .collect();
    if offered.is_empty() {
        projekt_i18n::t!("camera.error.no_supported_format", device = info.name)
    } else {
        let wanted = request.format.map_or("?", |f| f.name());
        projekt_i18n::t!("camera.error.format_not_offered", device = info.name, format = wanted, offered = offered.join(", "))
    }
}

// ---- virtual devices and hardware switch ---------------------------------------------------

/// Generator of the frames of a virtual device: raw bytes of frame number `n` (from 1) in the
/// mode's pixel format, rows packed (JPEG bytes for MJPEG).
pub type FrameGenerator = Arc<dyn Fn(&Mode, u64) -> Vec<u8> + Send + Sync>;

struct VirtualDevice {
    info: DeviceInfo,
    generator: FrameGenerator,
}

static VIRTUAL: RwLock<Vec<VirtualDevice>> = RwLock::new(Vec::new());
static HARDWARE: AtomicBool = AtomicBool::new(true);

/// Adds (or replaces) a virtual device: it is listed after the real ones and streams the frames
/// of `generator` at the requested rate. For the tests, and to try a graph without a camera.
pub fn add_virtual_device(name: &str, formats: Vec<FormatOption>, generator: FrameGenerator) {
    let mut v = VIRTUAL.write().unwrap_or_else(|e| e.into_inner());
    v.retain(|d| d.info.name != name);
    v.push(VirtualDevice { info: DeviceInfo { name: name.to_string(), id: format!("virtual:{name}"), formats }, generator });
}

/// Removes a virtual device (an open stream on it is lost, as when a camera is unplugged).
pub fn remove_virtual_device(name: &str) {
    VIRTUAL.write().unwrap_or_else(|e| e.into_inner()).retain(|d| d.info.name != name);
}

/// Shows or hides the real devices (hidden: only the virtual devices exist). The tests hide
/// them so that they never open the user's camera.
pub fn set_hardware_enabled(enabled: bool) {
    HARDWARE.store(enabled, Ordering::Relaxed);
}

fn virtual_generator(id: &str) -> Option<FrameGenerator> {
    VIRTUAL.read().unwrap_or_else(|e| e.into_inner()).iter().find(|d| d.info.id == id).map(|d| d.generator.clone())
}

struct VirtualStream {
    id: String,
    mode: Mode,
    generator: FrameGenerator,
    n: u64,
    next: Instant,
}

impl Stream for VirtualStream {
    fn mode(&self) -> Mode {
        self.mode
    }

    fn next_frame(&mut self) -> Result<Option<CameraFrame>, String> {
        if virtual_generator(&self.id).is_none() {
            return Err(projekt_i18n::t!("camera.error.unplugged"));
        }
        let now = Instant::now();
        if now < self.next {
            std::thread::sleep((self.next - now).min(Duration::from_millis(200)));
            if Instant::now() < self.next {
                return Ok(None);
            }
        }
        let period = Duration::from_secs_f32(1.0 / if self.mode.fps > 0.0 { self.mode.fps } else { 30.0 });
        self.next = (self.next + period).max(Instant::now());
        self.n += 1;
        let bytes = (self.generator)(&self.mode, self.n);
        pack_frame(self.mode.format, self.mode.width, self.mode.height, None, &bytes).map(Some)
    }
}

// ---- enumeration -----------------------------------------------------------------------------

/// Devices present now (real ones if enabled, then virtual ones), names made unique. With
/// `formats` false, the formats of real devices may be left empty (quicker on Windows).
/// Blocking (opens the devices to query them): never call it from the render thread, see
/// [`device_list`].
pub fn scan(formats: bool) -> Vec<DeviceInfo> {
    let mut devices = if HARDWARE.load(Ordering::Relaxed) { hardware_devices(formats) } else { Vec::new() };
    unique_names(&mut devices);
    let taken: Vec<String> = devices.iter().map(|d| d.name.clone()).collect();
    for v in VIRTUAL.read().unwrap_or_else(|e| e.into_inner()).iter() {
        if !taken.contains(&v.info.name) {
            devices.push(v.info.clone());
        }
    }
    devices
}

/// Fills in the formats of a device listed without them.
fn with_formats(mut info: DeviceInfo) -> DeviceInfo {
    if info.formats.is_empty() && !info.id.starts_with("virtual:") {
        info.formats = hardware_formats(&info.id);
    }
    info
}

fn open_stream(info: &DeviceInfo, mode: Mode) -> Result<Box<dyn Stream>, String> {
    if let Some(generator) = virtual_generator(&info.id) {
        return Ok(Box::new(VirtualStream { id: info.id.clone(), mode, generator, n: 0, next: Instant::now() }));
    }
    open_hardware(&info.id, mode)
}

#[cfg(target_os = "linux")]
fn hardware_devices(formats: bool) -> Vec<DeviceInfo> {
    v4l2::devices(formats)
}
#[cfg(target_os = "linux")]
fn hardware_formats(id: &str) -> Vec<FormatOption> {
    v4l2::formats(id)
}
#[cfg(target_os = "linux")]
fn open_hardware(id: &str, mode: Mode) -> Result<Box<dyn Stream>, String> {
    v4l2::open(id, mode).map(|s| Box::new(s) as Box<dyn Stream>)
}

#[cfg(windows)]
fn hardware_devices(formats: bool) -> Vec<DeviceInfo> {
    media_foundation::devices(formats)
}
#[cfg(windows)]
fn hardware_formats(id: &str) -> Vec<FormatOption> {
    media_foundation::formats(id)
}
#[cfg(windows)]
fn open_hardware(id: &str, mode: Mode) -> Result<Box<dyn Stream>, String> {
    media_foundation::open(id, mode).map(|s| Box::new(s) as Box<dyn Stream>)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn hardware_devices(_formats: bool) -> Vec<DeviceInfo> {
    Vec::new()
}
#[cfg(not(any(target_os = "linux", windows)))]
fn hardware_formats(_id: &str) -> Vec<FormatOption> {
    Vec::new()
}
#[cfg(not(any(target_os = "linux", windows)))]
fn open_hardware(_id: &str, _mode: Mode) -> Result<Box<dyn Stream>, String> {
    Err(projekt_i18n::t!("camera.error.platform"))
}

/// Cached device list, refreshed every three seconds by a watcher thread.
struct Watcher {
    list: RwLock<Arc<Vec<DeviceInfo>>>,
    /// Last time somebody read the list: the thread pauses when nobody looks.
    read: AtomicU64,
    origin: Instant,
}

static WATCHER: OnceLock<Arc<Watcher>> = OnceLock::new();

/// Known devices with their formats, without blocking: the first call starts a watcher thread
/// and returns an empty list until its first scan (a few milliseconds). Refreshed every three
/// seconds while it is read; the formats of a device already seen are kept.
pub fn device_list() -> Arc<Vec<DeviceInfo>> {
    let w = WATCHER.get_or_init(|| {
        let w = Arc::new(Watcher { list: RwLock::new(Arc::new(Vec::new())), read: AtomicU64::new(0), origin: Instant::now() });
        let t = w.clone();
        let _ = std::thread::Builder::new().name("projekt-camera-list".into()).spawn(move || watch(&t));
        w
    });
    w.read.store(w.origin.elapsed().as_millis() as u64, Ordering::Relaxed);
    w.list.read().map(|l| l.clone()).unwrap_or_default()
}

fn watch(w: &Watcher) {
    let mut known: Vec<DeviceInfo> = Vec::new();
    loop {
        let idle = w.origin.elapsed().as_millis() as u64 - w.read.load(Ordering::Relaxed) > 10_000;
        if !idle {
            let mut devices = scan(false);
            for d in devices.iter_mut() {
                if !d.formats.is_empty() {
                    continue;
                }
                match known.iter().find(|k| k.id == d.id && !k.formats.is_empty()) {
                    Some(k) => d.formats = k.formats.clone(),
                    None => d.formats = with_formats(d.clone()).formats,
                }
            }
            known = devices.clone();
            if let Ok(mut l) = w.list.write() {
                *l = Arc::new(devices);
            }
        }
        std::thread::sleep(Duration::from_secs(3));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn option(format: PixelFormat, width: u32, height: u32, rates: &[f32]) -> FormatOption {
        FormatOption { format, width, height, rates: rates.to_vec() }
    }

    /// Formats of a typical HD webcam: YUYV is slow in HD, MJPEG fast.
    fn webcam() -> Vec<FormatOption> {
        vec![
            option(PixelFormat::Yuyv, 640, 480, &[30.0, 15.0]),
            option(PixelFormat::Yuyv, 1280, 720, &[10.0]),
            option(PixelFormat::Yuyv, 1920, 1080, &[5.0]),
            option(PixelFormat::Mjpeg, 640, 480, &[30.0]),
            option(PixelFormat::Mjpeg, 1280, 720, &[60.0, 30.0]),
            option(PixelFormat::Mjpeg, 1920, 1080, &[30.0, 15.0]),
        ]
    }

    #[test]
    fn request_text_is_parsed() {
        assert_eq!(FormatRequest::parse("").unwrap(), FormatRequest::default());
        assert_eq!(FormatRequest::parse(" auto ").unwrap(), FormatRequest::default());
        let r = FormatRequest::parse("1920x1080@59.94 MJPEG").unwrap();
        assert_eq!(r, FormatRequest { size: Some((1920, 1080)), fps: Some(59.94), format: Some(PixelFormat::Mjpeg) });
        assert_eq!(FormatRequest::parse("@30").unwrap().fps, Some(30.0));
        assert_eq!(FormatRequest::parse("yuy2").unwrap().format, Some(PixelFormat::Yuyv));
        assert_eq!(FormatRequest::parse("1280X720").unwrap().size, Some((1280, 720)));
        for bad in ["1280", "x720", "1280x720@", "@0", "abc", "0x0"] {
            assert!(FormatRequest::parse(bad).is_err(), "{bad}");
        }
        // The text of a mode reads back as the same mode.
        let device = DeviceInfo { name: "c".into(), id: "c".into(), formats: webcam() };
        for m in device.modes() {
            let r = FormatRequest::parse(&m.text()).unwrap();
            assert_eq!(choose(&webcam(), &r), Some(m), "{}", m.text());
        }
    }

    #[test]
    fn mode_choice() {
        let c = |t: &str| choose(&webcam(), &FormatRequest::parse(t).unwrap()).map(|m| m.text());
        // Nothing requested: the largest smooth mode.
        assert_eq!(c("").as_deref(), Some("1920x1080@30 MJPEG"));
        // Size requested: highest rate at that size, uncompressed if equivalent.
        assert_eq!(c("1280x720").as_deref(), Some("1280x720@60 MJPEG"));
        assert_eq!(c("640x480").as_deref(), Some("640x480@30 YUYV"));
        // Nearest size and nearest rate.
        assert_eq!(c("1300x700@25").as_deref(), Some("1280x720@30 MJPEG"));
        // Format imposed.
        assert_eq!(c("1920x1080 YUYV").as_deref(), Some("1920x1080@5 YUYV"));
        assert_eq!(c("NV12"), None);
        // Rates unknown: the mode is still chosen, rate 0 (device default).
        let none = [option(PixelFormat::Nv12, 1920, 1080, &[])];
        assert_eq!(choose(&none, &FormatRequest::default()).unwrap().text(), "1920x1080 NV12");
    }

    #[test]
    fn devices_are_found_by_name_and_names_made_unique() {
        let d = |name: &str| DeviceInfo { name: name.into(), id: name.into(), formats: Vec::new() };
        let mut list = vec![d("USB Camera"), d("HDMI Capture"), d("USB Camera")];
        unique_names(&mut list);
        let names: Vec<&str> = list.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["USB Camera", "HDMI Capture", "USB Camera (2)"]);
        assert_eq!(find_device(&list, "").unwrap().name, "USB Camera");
        assert_eq!(find_device(&list, "USB Camera (2)").unwrap().name, "USB Camera (2)");
        assert_eq!(find_device(&list, "hdmi").unwrap().name, "HDMI Capture");
        assert!(find_device(&list, "Absent").is_none());
        assert!(find_device(&[], "").is_none());
    }

    #[test]
    fn fourcc_codes() {
        assert_eq!(PixelFormat::from_fourcc(fourcc(b"YUYV")), Some(PixelFormat::Yuyv));
        assert_eq!(PixelFormat::from_fourcc(fourcc(b"YUY2")), Some(PixelFormat::Yuyv));
        assert_eq!(PixelFormat::from_fourcc(fourcc(b"NV12")), Some(PixelFormat::Nv12));
        assert_eq!(PixelFormat::from_fourcc(fourcc(b"MJPG")), Some(PixelFormat::Mjpeg));
        assert_eq!(PixelFormat::from_fourcc(fourcc(b"H264")), None);
        let mut r = vec![15.0, 30.0, 0.0, 29.999, 60.0];
        order_rates(&mut r);
        assert_eq!(r, [60.0, 30.0, 15.0]);
        assert_eq!(rate_text(29.97), "29.97");
        assert_eq!(rate_text(30.0), "30");
        assert_eq!(rate_text(7.5), "7.5");
    }

    #[test]
    fn padded_rows_are_packed() {
        // YUYV 2x2 with rows padded to 8 bytes.
        let bytes = [1, 2, 3, 4, 0, 0, 0, 0, 5, 6, 7, 8];
        let f = pack_frame(PixelFormat::Yuyv, 2, 2, Some(8), &bytes).unwrap();
        assert_eq!((f.layout, f.data.as_slice()), (FrameLayout::Yuyv, &[1, 2, 3, 4, 5, 6, 7, 8][..]));
        // NV12 4x2: two Y rows and one UV row, stride 6.
        let bytes = [1, 2, 3, 4, 9, 9, 5, 6, 7, 8, 9, 9, 10, 11, 12, 13];
        let f = pack_frame(PixelFormat::Nv12, 4, 2, Some(6), &bytes).unwrap();
        assert_eq!(f.data, [1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13]);
        // Too short: a clear error, no panic.
        assert!(pack_frame(PixelFormat::Nv12, 4, 2, None, &[0; 5]).is_err());
        assert!(pack_frame(PixelFormat::Mjpeg, 4, 2, None, &[0; 5]).is_err());
    }

    #[test]
    fn mjpeg_frame_is_decoded() {
        let img = image::RgbImage::from_fn(32, 16, |x, _| if x < 16 { image::Rgb([250, 10, 10]) } else { image::Rgb([10, 10, 250]) });
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 95).encode_image(&img).unwrap();
        let f = pack_frame(PixelFormat::Mjpeg, 32, 16, None, &jpeg).unwrap();
        assert_eq!((f.layout, f.width, f.height, f.data.len()), (FrameLayout::Rgba, 32, 16, 32 * 16 * 4));
        let left = &f.data[(8 * 32 + 4) * 4..][..3];
        let right = &f.data[(8 * 32 + 28) * 4..][..3];
        assert!(left[0] > 200 && left[2] < 50 && right[2] > 200 && right[0] < 50, "{left:?} {right:?}");
    }

    #[test]
    fn reference_conversion_of_grey_and_red() {
        // Limited range BT.601: Y 235 white, (81, 90, 240) red.
        let yuyv = CameraFrame {
            layout: FrameLayout::Yuyv,
            width: 2,
            height: 1,
            data: vec![235, 128, 81, 128],
            matrix: None,
            full_range: None,
            sequence: 1,
        };
        let rgba = to_rgba(&yuyv, YuvMatrix::Bt601, false);
        assert_eq!(&rgba[..4], &[255, 255, 255, 255]);
        // Y 81 without chroma: grey (81 - 16) * 255 / 219.
        assert_eq!(&rgba[4..], &[76, 76, 76, 255]);
        let red = CameraFrame { data: vec![81, 90, 81, 240], ..yuyv };
        let rgba = to_rgba(&red, YuvMatrix::Bt601, false);
        assert!(rgba[0] > 250 && rgba[1] < 5 && rgba[2] < 5, "{rgba:?}");
    }

    #[test]
    fn virtual_device_streams_and_is_lost_when_removed() {
        set_hardware_enabled(false);
        let name = "projekt-test-virtual-camera-video";
        let generator: FrameGenerator = Arc::new(|m: &Mode, n: u64| vec![(n % 256) as u8; (m.width * m.height * 2) as usize]);
        add_virtual_device(name, vec![option(PixelFormat::Yuyv, 4, 2, &[100.0])], generator);
        let cam = Camera::open(name.into(), FormatRequest::default(), None);
        let start = Instant::now();
        while cam.latest().is_none() && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        let f = cam.latest().expect("a frame from the virtual device");
        assert_eq!((f.layout, f.width, f.height, f.data.len()), (FrameLayout::Yuyv, 4, 2, 16));
        assert!(matches!(cam.status(), CameraStatus::Running { .. }));
        remove_virtual_device(name);
        let start = Instant::now();
        while !matches!(cam.status(), CameraStatus::Missing | CameraStatus::Lost(_)) && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(matches!(cam.status(), CameraStatus::Missing | CameraStatus::Lost(_)), "{:?}", cam.status());
    }
}
