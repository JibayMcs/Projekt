//! Screen and window capture (`texture.screen_capture`, see docs/dev/td/capture-ecran.md).
//!
//! - Linux, X11 session: core `GetImage`, through MIT-SHM when the server is local, XFixes for
//!   the cursor, RandR for the monitors.
//! - Linux, Wayland session: the screens go through the desktop (`portal` module: ScreenCast of
//!   xdg-desktop-portal, then PipeWire, loaded at run time). XWayland windows stay on X11. The
//!   source `portal` asks for that path in any session. See [`platform_note`].
//! - Windows: DXGI Desktop Duplication for the screens (GDI `BitBlt` as a fallback), GDI
//!   `PrintWindow` for the windows.
//!
//! [`ScreenCapture::open`] starts a dedicated capture thread and returns at once: the render
//! thread never waits. It reads the last frame with [`ScreenCapture::latest`] (no queue). The
//! thread looks the source up by name ([`find_source`]), grabs at most `max_fps` frames per
//! second, and looks again when the source goes away (window closed, monitor unplugged).
//!
//! Frames are BGRA, 8 bits per component, rows packed, alpha 255: the engine uploads them as
//! `Bgra8Unorm` without any conversion pass.
//!
//! [`source_list`] gives the screens and windows without blocking (a watcher thread refreshes
//! it). Virtual sources ([`add_virtual_source`]) feed the same path without a display, for the
//! tests; [`set_system_enabled`] hides the real sources.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
mod x11;
#[cfg(target_os = "linux")]
use x11 as system;
#[cfg(target_os = "linux")]
mod portal;

#[cfg(windows)]
mod win;
#[cfg(windows)]
use win as system;

/// Kind of a capture source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SourceKind {
    Screen,
    Window,
}

impl SourceKind {
    /// Prefix of the source in the `source` parameter (`screen: DP-1`, `window: Firefox`).
    pub fn prefix(self) -> &'static str {
        match self {
            SourceKind::Screen => "screen",
            SourceKind::Window => "window",
        }
    }
}

/// A screen or a window that can be captured.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceInfo {
    pub kind: SourceKind,
    /// Monitor name (`DP-1`, `DISPLAY1`) or window title, made unique (`Terminal (2)`).
    pub name: String,
    /// System identifier: `x11:0x3a00007`, `hwnd:0x1f04a2`, `monitor:DP-1`, `virtual:<name>`.
    pub id: String,
    /// Position on the desktop and size, in pixels.
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// The primary monitor (screens only).
    pub primary: bool,
    /// Handle of the backend (X window, monitor index, HWND).
    pub handle: u64,
}

impl SourceInfo {
    /// Exact text to write in the `source` parameter to pick this source.
    pub fn value(&self) -> String {
        format!("{}: {}", self.kind.prefix(), self.name)
    }
}

/// Part of the source to capture, in pixels of the source. A zero width or height extends to the
/// right or bottom edge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl Region {
    /// The region clipped to a source of `width` x `height`: `(x, y, width, height)`, or `None`
    /// when nothing of it lies inside the source.
    pub fn clip(&self, width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
        if self.x >= width || self.y >= height {
            return None;
        }
        let w = if self.width == 0 { width - self.x } else { self.width.min(width - self.x) };
        let h = if self.height == 0 { height - self.y } else { self.height.min(height - self.y) };
        (w > 0 && h > 0).then_some((self.x, self.y, w, h))
    }
}

/// Settings that change without reopening the source.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CaptureOptions {
    pub region: Region,
    pub cursor: bool,
    /// Frames per second at most (clamped to 1..=240).
    pub max_fps: f32,
}

impl Default for CaptureOptions {
    fn default() -> Self {
        Self { region: Region::default(), cursor: true, max_fps: 30.0 }
    }
}

/// A captured frame: BGRA, rows packed, alpha 255.
#[derive(Clone, Debug)]
pub struct ScreenFrame {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
    /// Number of the frame since the capture started (from 1).
    pub sequence: u64,
}

/// Parsed value of the `source` parameter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceRequest {
    /// Kind forced by a `screen:` or `window:` prefix.
    pub kind: Option<SourceKind>,
    /// Name, part of a name, number (screens) or identifier; empty: the primary screen.
    pub name: String,
}

impl SourceRequest {
    pub fn parse(text: &str) -> Self {
        let text = text.trim();
        if let Some((prefix, rest)) = text.split_once(':') {
            let kind = match prefix.trim().to_ascii_lowercase().as_str() {
                "screen" | "monitor" | "display" => Some(SourceKind::Screen),
                "window" => Some(SourceKind::Window),
                _ => None,
            };
            if kind.is_some() {
                return Self { kind, name: rest.trim().to_string() };
            }
        }
        Self { kind: None, name: text.to_string() }
    }
}

/// Source of `sources` asked by `wanted` (value of the `source` parameter):
/// - empty (or `screen:` alone): the primary screen, else the first screen;
/// - exact name, then exact identifier, then screen number (`screen: 2`, from 1), then a name
///   containing the text (case ignored); screens before windows when no prefix is given.
pub fn find_source<'a>(sources: &'a [SourceInfo], wanted: &str) -> Option<&'a SourceInfo> {
    let request = SourceRequest::parse(wanted);
    let of_kind = |k: SourceKind| request.kind.is_none_or(|r| r == k);
    let candidates = || sources.iter().filter(|s| of_kind(s.kind));
    if request.name.is_empty() {
        if request.kind == Some(SourceKind::Window) {
            return None;
        }
        let screens = || sources.iter().filter(|s| s.kind == SourceKind::Screen);
        return screens().find(|s| s.primary).or_else(|| screens().next());
    }
    let name = request.name.as_str();
    if let Some(s) = candidates().find(|s| s.name == name) {
        return Some(s);
    }
    if let Some(s) = candidates().find(|s| s.id.eq_ignore_ascii_case(name)) {
        return Some(s);
    }
    if let Ok(n) = name.parse::<usize>()
        && n >= 1
        && let Some(s) = sources.iter().filter(|s| s.kind == SourceKind::Screen && of_kind(s.kind)).nth(n - 1)
    {
        return Some(s);
    }
    let lower = name.to_lowercase();
    let contains = |k: SourceKind| candidates().find(|s| s.kind == k && s.name.to_lowercase().contains(&lower));
    contains(SourceKind::Screen).or_else(|| contains(SourceKind::Window))
}

/// Makes the names unique within each kind: the second `Terminal` becomes `Terminal (2)`.
pub fn make_unique(sources: &mut [SourceInfo]) {
    for i in 1..sources.len() {
        let (before, rest) = sources.split_at_mut(i);
        let s = &mut rest[0];
        let same = before.iter().filter(|o| o.kind == s.kind && (o.name == s.name || o.name.starts_with(&format!("{} (", s.name)))).count();
        if same > 0 {
            let base = s.name.clone();
            let mut n = same + 1;
            while before.iter().any(|o| o.kind == s.kind && o.name == format!("{base} ({n})")) {
                n += 1;
            }
            s.name = format!("{base} ({n})");
        }
    }
}

/// Layout of 32-bit pixels returned by a system capture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelLayout {
    /// Pixels are little-endian 32-bit words (X11 `LSBFirst`, always the case on Windows).
    pub little_endian: bool,
    pub red_mask: u32,
    pub green_mask: u32,
    pub blue_mask: u32,
}

impl PixelLayout {
    /// The usual layout: bytes B, G, R, X in memory.
    pub const BGRX: PixelLayout = PixelLayout { little_endian: true, red_mask: 0x00ff_0000, green_mask: 0x0000_ff00, blue_mask: 0x0000_00ff };
}

/// Converts 32-bit pixels (`stride` bytes per row) to packed BGRA with alpha 255. Masks must
/// be 8 bits wide; `None` otherwise, or when `data` is too short.
pub fn to_bgra(data: &[u8], width: u32, height: u32, stride: usize, layout: PixelLayout) -> Option<Vec<u8>> {
    let (w, h) = (width as usize, height as usize);
    if stride < w * 4 || data.len() < stride * h.saturating_sub(1) + w * 4 {
        return None;
    }
    let mut out = Vec::with_capacity(w * h * 4);
    if layout == PixelLayout::BGRX {
        for y in 0..h {
            out.extend_from_slice(&data[y * stride..y * stride + w * 4]);
        }
        for p in out.as_chunks_mut::<4>().0 {
            p[3] = 255;
        }
        return Some(out);
    }
    let shift = |mask: u32| (mask.count_ones() == 8).then(|| mask.trailing_zeros());
    let (r, g, b) = (shift(layout.red_mask)?, shift(layout.green_mask)?, shift(layout.blue_mask)?);
    for y in 0..h {
        for bytes in data[y * stride..y * stride + w * 4].as_chunks::<4>().0 {
            let bytes = *bytes;
            let v = if layout.little_endian { u32::from_le_bytes(bytes) } else { u32::from_be_bytes(bytes) };
            out.extend_from_slice(&[(v >> b) as u8, (v >> g) as u8, (v >> r) as u8, 255]);
        }
    }
    Some(out)
}

/// Draws a cursor image (ARGB words, premultiplied alpha, as given by XFixes) over a BGRA frame,
/// its top-left corner at (`x`, `y`) in frame pixels (may be partly or fully outside).
pub fn blend_cursor(frame: &mut [u8], (width, height): (u32, u32), (x, y): (i32, i32), (cursor_width, cursor_height): (u32, u32), argb: &[u32]) {
    for cy in 0..cursor_height as i32 {
        let fy = y + cy;
        if fy < 0 || fy >= height as i32 {
            continue;
        }
        for cx in 0..cursor_width as i32 {
            let fx = x + cx;
            if fx < 0 || fx >= width as i32 {
                continue;
            }
            let Some(&c) = argb.get((cy as u32 * cursor_width + cx as u32) as usize) else { return };
            let a = c >> 24;
            if a == 0 {
                continue;
            }
            let i = ((fy as u32 * width + fx as u32) * 4) as usize;
            let inv = 255 - a;
            for (k, shift) in [(0, 0), (1, 8), (2, 16)] {
                let src = (c >> shift) & 0xff;
                let dst = u32::from(frame[i + k]);
                frame[i + k] = (src + (dst * inv + 127) / 255).min(255) as u8;
            }
            frame[i + 3] = 255;
        }
    }
}

/// Error of one grab.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum GrabError {
    /// The source is gone (window closed or minimized, monitor unplugged): look for it again.
    Lost(String),
    /// The capture failed and the source should be reopened after a pause.
    Failed(String),
}

/// An open source, grabbing on the capture thread.
pub(crate) trait Grabber {
    fn grab(&mut self, options: &CaptureOptions) -> Result<(u32, u32, Vec<u8>), GrabError>;
}

/// State of a [`ScreenCapture`].
#[derive(Clone, Debug, PartialEq)]
pub enum CaptureStatus {
    /// Looking for the source and opening it.
    Opening,
    /// The dialog of the desktop is open: the user chooses what to share.
    AwaitingUser,
    /// Capturing `source` (value of the `source` parameter), frames of `width` x `height`.
    Running { source: String, width: u32, height: u32 },
    /// No source of this name: retried every second.
    Missing,
    /// The source exists but the capture is refused or impossible (message for the user):
    /// retried every two seconds, except for a source of the desktop (`portal`).
    Failed(String),
    /// The source went away: the capture thread looks for it again.
    Lost(String),
}

struct Shared {
    latest: Mutex<Option<Arc<ScreenFrame>>>,
    status: Mutex<CaptureStatus>,
    options: Mutex<CaptureOptions>,
    stop: AtomicBool,
    finished: AtomicBool,
    /// Frames captured per second (bits of an f32), measured on one-second windows.
    fps: AtomicU32,
    sequence: AtomicU64,
}

impl Shared {
    fn new(options: CaptureOptions) -> Self {
        Self {
            latest: Mutex::new(None),
            status: Mutex::new(CaptureStatus::Opening),
            options: Mutex::new(options),
            stop: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            fps: AtomicU32::new(0),
            sequence: AtomicU64::new(0),
        }
    }
}

/// A source captured on a dedicated thread (see the module).
pub struct ScreenCapture {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl ScreenCapture {
    /// Captures the source named `source` (value of the `source` parameter). Returns at once.
    pub fn open(source: String, options: CaptureOptions) -> ScreenCapture {
        let shared = Arc::new(Shared::new(options));
        let s = shared.clone();
        let thread = std::thread::Builder::new()
            .name("projekt-screen-capture".into())
            .spawn(move || {
                capture(&s, &source);
                s.finished.store(true, Ordering::Relaxed);
            })
            .ok();
        if thread.is_none() {
            *shared.status.lock().unwrap() = CaptureStatus::Failed(projekt_i18n::t!("screen.error.thread"));
            shared.finished.store(true, Ordering::Relaxed);
        }
        ScreenCapture { shared, thread }
    }

    /// Changes the region, the cursor and the rate without reopening the source.
    pub fn set_options(&self, options: CaptureOptions) {
        if let Ok(mut o) = self.shared.options.lock() {
            *o = options;
        }
    }

    /// Last captured frame, without waiting (`None` if the capture thread holds the lock or if
    /// nothing came yet).
    pub fn latest(&self) -> Option<Arc<ScreenFrame>> {
        self.shared.latest.try_lock().ok().and_then(|l| l.clone())
    }

    /// Number of the last captured frame (0: none yet).
    pub fn sequence(&self) -> u64 {
        self.shared.sequence.load(Ordering::Relaxed)
    }

    pub fn status(&self) -> CaptureStatus {
        self.shared.status.lock().map(|s| s.clone()).unwrap_or(CaptureStatus::Opening)
    }

    /// Frames captured per second over the last second.
    pub fn fps(&self) -> f32 {
        f32::from_bits(self.shared.fps.load(Ordering::Relaxed))
    }

    /// True once the capture thread has ended (after a drop, or if it could not start).
    pub fn finished(&self) -> bool {
        self.shared.finished.load(Ordering::Relaxed)
    }

    /// Shared flag telling when the capture thread has ended, kept after the drop (tests).
    pub fn finished_flag(&self) -> impl Fn() -> bool + Send + 'static {
        let s = self.shared.clone();
        move || s.finished.load(Ordering::Relaxed)
    }
}

impl Drop for ScreenCapture {
    /// Asks the capture thread to stop, without waiting for it (it ends within one frame).
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.thread.take();
    }
}

/// To call when the user turns off a node capturing `source`, or changes its source: a refused or
/// interrupted source of the desktop may then be asked again (see the `portal` module). Without
/// it, a refusal holds until Projekt is restarted.
pub fn allow_portal_again(source: &str) {
    #[cfg(target_os = "linux")]
    portal::allow_again(source);
    #[cfg(not(target_os = "linux"))]
    let _ = source;
}

/// Sleeps `d` in small steps; false if the stop was requested.
fn pause(shared: &Shared, d: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < d {
        if shared.stop.load(Ordering::Relaxed) {
            return false;
        }
        std::thread::sleep((d - start.elapsed()).min(Duration::from_millis(20)));
    }
    !shared.stop.load(Ordering::Relaxed)
}

fn set_status(shared: &Shared, status: CaptureStatus) {
    if let Ok(mut s) = shared.status.lock() {
        *s = status;
    }
}

/// Opens a source: a virtual one, or one of the system.
fn open_grabber(source: &SourceInfo) -> Result<Box<dyn Grabber>, String> {
    if let Some(name) = source.id.strip_prefix("virtual:") {
        let generator = registry().read().ok().and_then(|r| r.iter().find(|v| v.info.name == name).map(|v| v.generator.clone()));
        return match generator {
            Some(g) => Ok(Box::new(VirtualGrabber { name: name.to_string(), generator: g, start: Instant::now() })),
            None => Err(projekt_i18n::t!("screen.error.gone")),
        };
    }
    system_open(source)
}

#[cfg(any(target_os = "linux", windows))]
fn system_open(source: &SourceInfo) -> Result<Box<dyn Grabber>, String> {
    system::open(source)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn system_open(_source: &SourceInfo) -> Result<Box<dyn Grabber>, String> {
    Err(projekt_i18n::t!("screen.error.platform"))
}

/// Source to capture through the desktop, known from the text of `source` alone. Virtual sources
/// come first, and nothing real is opened when the system is hidden.
#[cfg(target_os = "linux")]
fn portal_source(wanted: &str) -> Option<Result<portal::Source, String>> {
    let hidden = !SYSTEM_ENABLED.load(Ordering::Relaxed);
    if let Some(source) = portal::explicit(wanted) {
        return Some(if hidden { Err(projekt_i18n::t!("screen.error.platform")) } else { Ok(source) });
    }
    if hidden || !x11::wayland_session() {
        return None;
    }
    let source = portal::of_wayland(wanted)?;
    let virtual_sources: Vec<SourceInfo> = registry().read().map(|r| r.iter().map(|v| v.info.clone()).collect()).unwrap_or_default();
    find_source(&virtual_sources, wanted).is_none().then_some(Ok(source))
}

/// Body of the capture thread: find, open, grab, look again.
fn capture(shared: &Shared, wanted: &str) {
    #[cfg(target_os = "linux")]
    match portal_source(wanted) {
        Some(Ok(source)) => return portal::capture(shared, &source),
        Some(Err(e)) => return set_status(shared, CaptureStatus::Failed(e)),
        None => {}
    }
    while !shared.stop.load(Ordering::Relaxed) {
        let sources = match scan() {
            Ok(s) => s,
            Err(e) => {
                set_status(shared, CaptureStatus::Failed(e));
                shared.fps.store(0, Ordering::Relaxed);
                if !pause(shared, Duration::from_secs(2)) {
                    return;
                }
                continue;
            }
        };
        let Some(found) = find_source(&sources, wanted).cloned() else {
            set_status(shared, CaptureStatus::Missing);
            shared.fps.store(0, Ordering::Relaxed);
            if !pause(shared, Duration::from_secs(1)) {
                return;
            }
            continue;
        };
        // A screen named without its prefix: XWayland would only show its own windows.
        #[cfg(target_os = "linux")]
        if found.kind == SourceKind::Screen && !found.id.starts_with("virtual:") && x11::wayland_session() {
            return portal::capture(shared, &portal::screen(wanted.trim()));
        }
        let mut grabber = match open_grabber(&found) {
            Ok(g) => g,
            Err(e) => {
                set_status(shared, CaptureStatus::Failed(e));
                if !pause(shared, Duration::from_secs(2)) {
                    return;
                }
                continue;
            }
        };
        let (mut window, mut count) = (Instant::now(), 0u32);
        let mut last_size = None;
        loop {
            if shared.stop.load(Ordering::Relaxed) {
                return;
            }
            let options = shared.options.lock().map(|o| *o).unwrap_or_default();
            let period = Duration::from_secs_f32(1.0 / options.max_fps.clamp(1.0, 240.0));
            let started = Instant::now();
            match grabber.grab(&options) {
                Ok((width, height, data)) => {
                    if last_size != Some((width, height)) {
                        last_size = Some((width, height));
                        set_status(shared, CaptureStatus::Running { source: found.value(), width, height });
                    }
                    let sequence = shared.sequence.load(Ordering::Relaxed) + 1;
                    let frame = Arc::new(ScreenFrame { width, height, data, sequence });
                    if let Ok(mut l) = shared.latest.lock() {
                        *l = Some(frame);
                    }
                    shared.sequence.store(sequence, Ordering::Relaxed);
                    count += 1;
                }
                Err(GrabError::Lost(e)) => {
                    set_status(shared, CaptureStatus::Lost(e));
                    shared.fps.store(0, Ordering::Relaxed);
                    if !pause(shared, Duration::from_millis(500)) {
                        return;
                    }
                    break;
                }
                Err(GrabError::Failed(e)) => {
                    set_status(shared, CaptureStatus::Failed(e));
                    shared.fps.store(0, Ordering::Relaxed);
                    if !pause(shared, Duration::from_secs(2)) {
                        return;
                    }
                    break;
                }
            }
            let elapsed = window.elapsed();
            if elapsed >= Duration::from_secs(1) {
                shared.fps.store((count as f32 / elapsed.as_secs_f32()).to_bits(), Ordering::Relaxed);
                (window, count) = (Instant::now(), 0);
            }
            if let Some(rest) = period.checked_sub(started.elapsed())
                && !pause(shared, rest)
            {
                return;
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Source list.

/// Every source: the system ones (unless hidden by [`set_system_enabled`]) then the virtual ones.
/// Blocks for the time of a system query (a few milliseconds).
pub fn scan() -> Result<Vec<SourceInfo>, String> {
    let mut sources = if SYSTEM_ENABLED.load(Ordering::Relaxed) { system_list()? } else { Vec::new() };
    if let Ok(r) = registry().read() {
        sources.extend(r.iter().map(|v| v.info.clone()));
    }
    Ok(sources)
}

#[cfg(any(target_os = "linux", windows))]
fn system_list() -> Result<Vec<SourceInfo>, String> {
    let mut sources = system::list()?;
    make_unique(&mut sources);
    Ok(sources)
}

#[cfg(not(any(target_os = "linux", windows)))]
fn system_list() -> Result<Vec<SourceInfo>, String> {
    Err(projekt_i18n::t!("screen.error.platform"))
}

/// Limit of the platform worth telling the user (Wayland session on Linux), if any.
pub fn platform_note() -> Option<String> {
    #[cfg(target_os = "linux")]
    {
        x11::platform_note()
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

struct Watcher {
    list: RwLock<Arc<Vec<SourceInfo>>>,
    error: RwLock<Option<String>>,
    /// Milliseconds since `origin` of the last read.
    read: AtomicU64,
    origin: Instant,
}

static WATCHER: OnceLock<Arc<Watcher>> = OnceLock::new();

fn watcher() -> &'static Arc<Watcher> {
    WATCHER.get_or_init(|| {
        let w = Arc::new(Watcher {
            list: RwLock::new(Arc::new(Vec::new())),
            error: RwLock::new(None),
            read: AtomicU64::new(0),
            origin: Instant::now(),
        });
        let t = w.clone();
        let _ = std::thread::Builder::new().name("projekt-screen-list".into()).spawn(move || watch(&t));
        w
    })
}

/// Known screens and windows, without blocking: the first call starts a watcher thread and
/// returns an empty list until its first scan. Refreshed every two seconds while it is read.
pub fn source_list() -> Arc<Vec<SourceInfo>> {
    let w = watcher();
    w.read.store(w.origin.elapsed().as_millis() as u64, Ordering::Relaxed);
    w.list.read().map(|l| l.clone()).unwrap_or_default()
}

/// Error of the last scan of the watcher (no display, connection refused), if any.
pub fn source_list_error() -> Option<String> {
    watcher().error.read().ok().and_then(|e| e.clone())
}

fn watch(w: &Watcher) {
    loop {
        let idle = w.origin.elapsed().as_millis() as u64 - w.read.load(Ordering::Relaxed) > 10_000;
        if !idle {
            let (list, error) = match scan() {
                Ok(l) => (l, None),
                Err(e) => (Vec::new(), Some(e)),
            };
            if let Ok(mut l) = w.list.write() {
                *l = Arc::new(list);
            }
            if let Ok(mut e) = w.error.write() {
                *e = error;
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

// ---------------------------------------------------------------------------------------------
// Virtual sources (tests, demos without a display).

/// Builds the full BGRA image of a virtual source: (width, height, seconds since opening).
pub type SourceGenerator = Arc<dyn Fn(u32, u32, f32) -> Vec<u8> + Send + Sync>;

struct VirtualSource {
    info: SourceInfo,
    generator: SourceGenerator,
}

fn registry() -> &'static RwLock<Vec<VirtualSource>> {
    static REGISTRY: OnceLock<RwLock<Vec<VirtualSource>>> = OnceLock::new();
    REGISTRY.get_or_init(|| RwLock::new(Vec::new()))
}

static SYSTEM_ENABLED: AtomicBool = AtomicBool::new(true);

/// Adds (or replaces) a virtual source of `width` x `height` whose frames come from `generator`.
pub fn add_virtual_source(kind: SourceKind, name: &str, width: u32, height: u32, generator: SourceGenerator) {
    let info = SourceInfo { kind, name: name.to_string(), id: format!("virtual:{name}"), x: 0, y: 0, width, height, primary: false, handle: 0 };
    if let Ok(mut r) = registry().write() {
        r.retain(|v| v.info.name != name);
        r.push(VirtualSource { info, generator });
    }
}

/// Removes a virtual source: its captures see it go away.
pub fn remove_virtual_source(name: &str) {
    if let Ok(mut r) = registry().write() {
        r.retain(|v| v.info.name != name);
    }
}

/// Hides (false) or shows the real screens and windows, for tests that must not depend on the
/// machine's display.
pub fn set_system_enabled(enabled: bool) {
    SYSTEM_ENABLED.store(enabled, Ordering::Relaxed);
}

struct VirtualGrabber {
    name: String,
    generator: SourceGenerator,
    start: Instant,
}

impl Grabber for VirtualGrabber {
    fn grab(&mut self, options: &CaptureOptions) -> Result<(u32, u32, Vec<u8>), GrabError> {
        let size = registry().read().ok().and_then(|r| r.iter().find(|v| v.info.name == self.name).map(|v| (v.info.width, v.info.height)));
        let Some((w, h)) = size else { return Err(GrabError::Lost(projekt_i18n::t!("screen.error.gone"))) };
        let full = (self.generator)(w, h, self.start.elapsed().as_secs_f32());
        crop(&full, w, h, &options.region)
    }
}

/// Cuts `region` out of a packed BGRA image.
pub(crate) fn crop(full: &[u8], width: u32, height: u32, region: &Region) -> Result<(u32, u32, Vec<u8>), GrabError> {
    let (x, y, w, h) = region.clip(width, height).ok_or_else(|| GrabError::Failed(region_error(region, width, height)))?;
    if (x, y, w, h) == (0, 0, width, height) {
        return Ok((w, h, full.to_vec()));
    }
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for row in y..y + h {
        let start = ((row * width + x) * 4) as usize;
        out.extend_from_slice(&full[start..start + (w * 4) as usize]);
    }
    Ok((w, h, out))
}

/// Message for a region that lies outside the source.
pub(crate) fn region_error(region: &Region, width: u32, height: u32) -> String {
    projekt_i18n::t!("screen.error.region", x = region.x, y = region.y, width = width, height = height)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(kind: SourceKind, name: &str, primary: bool) -> SourceInfo {
        SourceInfo { kind, name: name.into(), id: format!("test:{name}"), x: 0, y: 0, width: 10, height: 10, primary, handle: 0 }
    }

    fn sources() -> Vec<SourceInfo> {
        vec![
            source(SourceKind::Screen, "HDMI-1", false),
            source(SourceKind::Screen, "DP-1", true),
            source(SourceKind::Window, "Mozilla Firefox", false),
            source(SourceKind::Window, "Terminal", false),
            source(SourceKind::Window, "HDMI-1 setup", false),
        ]
    }

    #[test]
    fn request_parsing() {
        assert_eq!(SourceRequest::parse(" window:  Firefox "), SourceRequest { kind: Some(SourceKind::Window), name: "Firefox".into() });
        assert_eq!(SourceRequest::parse("Screen: 2"), SourceRequest { kind: Some(SourceKind::Screen), name: "2".into() });
        // An unknown prefix is part of the name (titles may contain a colon).
        assert_eq!(SourceRequest::parse("Docs: notes").name, "Docs: notes");
        assert_eq!(SourceRequest::parse("").kind, None);
    }

    #[test]
    fn source_choice() {
        let s = sources();
        let name = |w: &str| find_source(&s, w).map(|x| x.name.as_str());
        assert_eq!(name(""), Some("DP-1"), "empty: the primary screen");
        assert_eq!(name("screen:"), Some("DP-1"));
        assert_eq!(name("window:"), None);
        assert_eq!(name("screen: 1"), Some("HDMI-1"), "numbers count screens from 1");
        assert_eq!(name("2"), Some("DP-1"));
        assert_eq!(name("screen: 3"), None);
        assert_eq!(name("firefox"), Some("Mozilla Firefox"), "part of a title, case ignored");
        assert_eq!(name("window: hdmi"), Some("HDMI-1 setup"), "the prefix restricts the kind");
        assert_eq!(name("hdmi"), Some("HDMI-1"), "screens before windows");
        assert_eq!(name("test:Terminal"), Some("Terminal"), "identifier");
        assert_eq!(name(&s[3].value()), Some("Terminal"), "the listed value finds its source");
        assert_eq!(name("window: Absent"), None);
        // Without a primary screen: the first one.
        let no_primary: Vec<SourceInfo> = s.iter().cloned().map(|mut x| {
            x.primary = false;
            x
        }).collect();
        assert_eq!(find_source(&no_primary, "").map(|x| x.name.as_str()), Some("HDMI-1"));
    }

    #[test]
    fn names_are_made_unique() {
        let mut s = vec![
            source(SourceKind::Window, "Terminal", false),
            source(SourceKind::Window, "Terminal", false),
            source(SourceKind::Screen, "Terminal", false),
            source(SourceKind::Window, "Terminal", false),
        ];
        make_unique(&mut s);
        let names: Vec<&str> = s.iter().map(|x| x.name.as_str()).collect();
        assert_eq!(names, ["Terminal", "Terminal (2)", "Terminal", "Terminal (3)"]);
    }

    #[test]
    fn region_clipping() {
        let r = |x, y, width, height| Region { x, y, width, height };
        assert_eq!(r(0, 0, 0, 0).clip(100, 50), Some((0, 0, 100, 50)));
        assert_eq!(r(10, 5, 0, 0).clip(100, 50), Some((10, 5, 90, 45)));
        assert_eq!(r(90, 40, 30, 30).clip(100, 50), Some((90, 40, 10, 10)));
        assert_eq!(r(100, 0, 10, 10).clip(100, 50), None);
        assert_eq!(r(0, 50, 0, 0).clip(100, 50), None);
    }

    #[test]
    fn crop_takes_the_region_rows() {
        let full: Vec<u8> = (0..4 * 3 * 4).map(|i| i as u8).collect();
        let (w, h, out) = crop(&full, 4, 3, &Region { x: 1, y: 1, width: 2, height: 0 }).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!(out, [20, 21, 22, 23, 24, 25, 26, 27, 36, 37, 38, 39, 40, 41, 42, 43]);
        assert!(matches!(crop(&full, 4, 3, &Region { x: 9, ..Default::default() }), Err(GrabError::Failed(_))));
    }

    #[test]
    fn pixel_conversion() {
        // Two pixels per row, one byte of padding per row... rounded to 4: stride 12.
        let data = [1, 2, 3, 0, 4, 5, 6, 0, 99, 99, 99, 99, 7, 8, 9, 0, 10, 11, 12, 0, 99, 99, 99, 99];
        let out = to_bgra(&data, 2, 2, 12, PixelLayout::BGRX).unwrap();
        assert_eq!(out, [1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255]);
        // Big-endian XRGB: bytes X R G B.
        let be = PixelLayout { little_endian: false, ..PixelLayout::BGRX };
        assert_eq!(to_bgra(&[0, 30, 20, 10], 1, 1, 4, be).unwrap(), [10, 20, 30, 255]);
        // Little-endian XBGR (red in the low byte): bytes R G B X.
        let rgbx = PixelLayout { little_endian: true, red_mask: 0xff, green_mask: 0xff00, blue_mask: 0xff_0000 };
        assert_eq!(to_bgra(&[30, 20, 10, 0], 1, 1, 4, rgbx).unwrap(), [10, 20, 30, 255]);
        // 10-bit masks and short buffers are refused.
        let deep = PixelLayout { little_endian: true, red_mask: 0x3ff0_0000, green_mask: 0xffc00, blue_mask: 0x3ff };
        assert_eq!(to_bgra(&[0; 4], 1, 1, 4, deep), None);
        assert_eq!(to_bgra(&[0; 7], 2, 1, 8, PixelLayout::BGRX), None);
    }

    #[test]
    fn cursor_blending() {
        let mut frame = vec![100u8; 3 * 2 * 4];
        // Opaque red, half transparent white (premultiplied), transparent.
        let cursor = [0xffff_0000u32, 0x8080_8080, 0x0000_0000, 0xff00_ff00];
        blend_cursor(&mut frame, (3, 2), (1, 0), (2, 2), &cursor);
        let px = |f: &[u8], x: usize, y: usize| [f[(y * 3 + x) * 4], f[(y * 3 + x) * 4 + 1], f[(y * 3 + x) * 4 + 2]];
        assert_eq!(px(&frame, 0, 0), [100, 100, 100]);
        assert_eq!(px(&frame, 1, 0), [0, 0, 255], "BGRA order");
        assert_eq!(px(&frame, 2, 0), [178, 178, 178]);
        assert_eq!(px(&frame, 1, 1), [100, 100, 100]);
        assert_eq!(px(&frame, 2, 1), [0, 255, 0]);
        // Partly outside: no panic, the visible part is drawn.
        blend_cursor(&mut frame, (3, 2), (-1, -1), (2, 2), &cursor);
        assert_eq!(px(&frame, 0, 0), [0, 255, 0]);
        blend_cursor(&mut frame, (3, 2), (50, 50), (2, 2), &cursor);
    }

    /// Real capture of the primary screen, skipped without a display (CI, headless machine).
    #[test]
    fn primary_screen_is_captured_when_a_display_exists() {
        // Never the dialog of the desktop in a test.
        #[cfg(target_os = "linux")]
        if x11::wayland_session() {
            eprintln!("Wayland session, test skipped");
            return;
        }
        let sources = match scan() {
            Ok(s) if s.iter().any(|x| x.kind == SourceKind::Screen) => s,
            other => {
                eprintln!("no screen to capture, test skipped: {other:?}");
                return;
            }
        };
        let screen = find_source(&sources, "").unwrap().clone();
        let options = CaptureOptions { region: Region { x: 0, y: 0, width: 64, height: 32 }, cursor: true, max_fps: 60.0 };
        let capture = ScreenCapture::open(String::new(), options);
        let start = Instant::now();
        while capture.latest().is_none() && start.elapsed() < Duration::from_secs(5) {
            if matches!(capture.status(), CaptureStatus::Failed(_)) {
                eprintln!("capture refused, test skipped: {:?}", capture.status());
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let f = capture.latest().unwrap_or_else(|| panic!("no frame: {:?}", capture.status()));
        assert_eq!((f.width, f.height), (64.min(screen.width), 32.min(screen.height)));
        assert_eq!(f.data.len(), (f.width * f.height * 4) as usize);
        assert!(f.data.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    }

    #[test]
    fn virtual_source_is_captured_then_lost_and_the_thread_ends_on_drop() {
        let name = "projekt-test-screen-virtual";
        add_virtual_source(SourceKind::Window, name, 8, 4, Arc::new(|w, h, _| vec![50; (w * h * 4) as usize]));
        let options = CaptureOptions { region: Region { x: 2, y: 1, width: 4, height: 0 }, cursor: false, max_fps: 120.0 };
        let capture = ScreenCapture::open(format!("window: {name}"), options);
        let wait = |done: &dyn Fn() -> bool| {
            let start = Instant::now();
            while !done() && start.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(5));
            }
            done()
        };
        assert!(wait(&|| capture.sequence() > 2), "{:?}", capture.status());
        let f = capture.latest().unwrap();
        assert_eq!((f.width, f.height, f.data.len()), (4, 3, 4 * 3 * 4));
        assert_eq!(capture.status(), CaptureStatus::Running { source: format!("window: {name}"), width: 4, height: 3 });
        // Live options: the region changes without reopening.
        capture.set_options(CaptureOptions { region: Region::default(), ..options });
        assert!(wait(&|| capture.latest().is_some_and(|f| f.width == 8)));
        remove_virtual_source(name);
        assert!(wait(&|| capture.status() == CaptureStatus::Missing), "{:?}", capture.status());
        let finished = capture.finished_flag();
        drop(capture);
        assert!(wait(&finished), "the capture thread ends after the drop");
    }
}
