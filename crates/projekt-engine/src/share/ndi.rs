//! NDI: sources sent and received on the local network.
//!
//! The NDI runtime is never linked: `libndi.so` (Linux) or `Processing.NDI.Lib.x64.dll`
//! (Windows) is loaded on first use, from `PROJEKT_NDI_LIBRARY` (a file), the folders of the
//! `NDI_RUNTIME_DIR_V6` / `_V5` / `_V4` variables that NDI Tools and the NDI Runtime set, then
//! the system search path. Without it, every NDI node carries a clear error and Projekt runs.
//! Only the exported C functions of the SDK are used (`NDIlib_*`), their structures are
//! declared below as in `Processing.NDI.structs.h`.
//!
//! Every NDI call runs on a dedicated thread: discovery (one for the process, started by the
//! first [`sources`] call), one sender per `output.ndi` node, one receiver per `texture.ndi`.

use std::ffi::{CStr, CString, c_char, c_void};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::output::Sink;
use super::pixels::{Frame, PixelLayout, compact_rows};

/// Name of the runtime library file.
#[cfg(windows)]
pub const LIBRARY_NAME: &str = "Processing.NDI.Lib.x64.dll";
#[cfg(not(windows))]
pub const LIBRARY_NAME: &str = "libndi.so";

/// Variable naming the runtime library file, checked first.
pub const LIBRARY_VAR: &str = "PROJEKT_NDI_LIBRARY";

const fn fourcc(s: &[u8; 4]) -> u32 {
    (s[0] as u32) | ((s[1] as u32) << 8) | ((s[2] as u32) << 16) | ((s[3] as u32) << 24)
}
const FOURCC_RGBA: u32 = fourcc(b"RGBA");
const FOURCC_RGBX: u32 = fourcc(b"RGBX");
const FOURCC_BGRA: u32 = fourcc(b"BGRA");
const FOURCC_BGRX: u32 = fourcc(b"BGRX");
const FRAME_FORMAT_PROGRESSIVE: i32 = 1;
const FRAME_TYPE_VIDEO: i32 = 1;
const RECV_COLOR_RGBX_RGBA: i32 = 2;
const RECV_BANDWIDTH_HIGHEST: i32 = 100;
const TIMECODE_SYNTHESIZE: i64 = i64::MAX;

#[repr(C)]
struct Source {
    name: *const c_char,
    url: *const c_char,
}

#[repr(C)]
struct FindCreate {
    show_local_sources: bool,
    groups: *const c_char,
    extra_ips: *const c_char,
}

#[repr(C)]
struct SendCreate {
    name: *const c_char,
    groups: *const c_char,
    clock_video: bool,
    clock_audio: bool,
}

#[repr(C)]
struct RecvCreateV3 {
    source: Source,
    color_format: i32,
    bandwidth: i32,
    allow_video_fields: bool,
    name: *const c_char,
}

#[repr(C)]
struct VideoFrameV2 {
    xres: i32,
    yres: i32,
    fourcc: u32,
    frame_rate_n: i32,
    frame_rate_d: i32,
    picture_aspect_ratio: f32,
    frame_format_type: i32,
    timecode: i64,
    data: *mut u8,
    line_stride_in_bytes: i32,
    metadata: *const c_char,
    timestamp: i64,
}

type Instance = *mut c_void;

/// The functions of the runtime used by Projekt.
pub struct Library {
    _lib: libloading::Library,
    /// File loaded.
    pub path: String,
    initialize: unsafe extern "C" fn() -> bool,
    find_create_v2: unsafe extern "C" fn(*const FindCreate) -> Instance,
    find_wait_for_sources: unsafe extern "C" fn(Instance, u32) -> bool,
    find_get_current_sources: unsafe extern "C" fn(Instance, *mut u32) -> *const Source,
    send_create: unsafe extern "C" fn(*const SendCreate) -> Instance,
    send_destroy: unsafe extern "C" fn(Instance),
    send_send_video_v2: unsafe extern "C" fn(Instance, *const VideoFrameV2),
    send_get_no_connections: unsafe extern "C" fn(Instance, u32) -> i32,
    recv_create_v3: unsafe extern "C" fn(*const RecvCreateV3) -> Instance,
    recv_destroy: unsafe extern "C" fn(Instance),
    recv_capture_v2: unsafe extern "C" fn(Instance, *mut VideoFrameV2, *mut c_void, *mut c_void, u32) -> i32,
    recv_free_video_v2: unsafe extern "C" fn(Instance, *const VideoFrameV2),
}

/// Files tried, in order.
pub fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(p) = std::env::var_os(LIBRARY_VAR).filter(|p| !p.is_empty()) {
        out.push(PathBuf::from(p));
    }
    for var in ["NDI_RUNTIME_DIR_V6", "NDI_RUNTIME_DIR_V5", "NDI_RUNTIME_DIR_V4"] {
        if let Some(dir) = std::env::var_os(var).filter(|p| !p.is_empty()) {
            out.push(PathBuf::from(dir).join(LIBRARY_NAME));
        }
    }
    if cfg!(windows) {
        out.push(PathBuf::from(LIBRARY_NAME));
    } else {
        for name in ["libndi.so.6", "libndi.so.5", "libndi.so"] {
            out.push(PathBuf::from(name));
        }
        for dir in ["/usr/local/lib", "/usr/lib", "/usr/lib/x86_64-linux-gnu", "/opt/ndi/lib"] {
            out.push(PathBuf::from(dir).join("libndi.so"));
        }
    }
    out
}

/// Loads the first runtime found among `paths`. The error says what to install.
pub fn load_from(paths: &[PathBuf]) -> Result<Library, String> {
    let mut last = String::new();
    for p in paths {
        // SAFETY: loading the NDI runtime runs its initializers, which have no requirement.
        match unsafe { libloading::Library::new(p) } {
            Ok(lib) => return bind(lib, p.display().to_string()),
            Err(e) => last = e.to_string(),
        }
    }
    log_missing(&last);
    Err(projekt_i18n::t!("share.ndi.error.no_runtime", library = LIBRARY_NAME, variable = LIBRARY_VAR))
}

fn log_missing(detail: &str) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| eprintln!("[projekt] NDI runtime not found ({detail})"));
}

fn bind(lib: libloading::Library, path: String) -> Result<Library, String> {
    macro_rules! sym {
        ($name:literal) => {
            // SAFETY: the type is the one of the SDK header for this exported function.
            match unsafe { lib.get($name) } {
                Ok(s) => *s,
                Err(_) => {
                    let name = String::from_utf8_lossy(&$name[..$name.len() - 1]).into_owned();
                    return Err(projekt_i18n::t!("share.ndi.error.symbol", path = path, name = name));
                }
            }
        };
    }
    Ok(Library {
        initialize: sym!(b"NDIlib_initialize\0"),
        find_create_v2: sym!(b"NDIlib_find_create_v2\0"),
        find_wait_for_sources: sym!(b"NDIlib_find_wait_for_sources\0"),
        find_get_current_sources: sym!(b"NDIlib_find_get_current_sources\0"),
        send_create: sym!(b"NDIlib_send_create\0"),
        send_destroy: sym!(b"NDIlib_send_destroy\0"),
        send_send_video_v2: sym!(b"NDIlib_send_send_video_v2\0"),
        send_get_no_connections: sym!(b"NDIlib_send_get_no_connections\0"),
        recv_create_v3: sym!(b"NDIlib_recv_create_v3\0"),
        recv_destroy: sym!(b"NDIlib_recv_destroy\0"),
        recv_capture_v2: sym!(b"NDIlib_recv_capture_v2\0"),
        recv_free_video_v2: sym!(b"NDIlib_recv_free_video_v2\0"),
        path,
        _lib: lib,
    })
}

/// The runtime of the process, loaded and initialized once (the result is kept, error included:
/// installing the runtime needs a restart of Projekt).
pub fn library() -> Result<&'static Library, String> {
    static LIB: OnceLock<Result<Library, String>> = OnceLock::new();
    LIB.get_or_init(|| {
        let lib = load_from(&candidates())?;
        // SAFETY: no requirement; false means the CPU is not supported by NDI.
        if !unsafe { (lib.initialize)() } {
            return Err(projekt_i18n::t!("share.ndi.error.initialize"));
        }
        Ok(lib)
    })
    .as_ref()
    .map_err(Clone::clone)
}

fn spawn(name: &str, f: impl FnOnce() + Send + 'static) -> Result<(), String> {
    std::thread::Builder::new().name(name.into()).spawn(f).map(|_| ()).map_err(|_| projekt_i18n::t!("share.error.thread"))
}

// ---- Discovery ---------------------------------------------------------------------------

#[derive(Default)]
struct Discovery {
    sources: Mutex<Vec<String>>,
    /// True once the first search round is over (before, an absent source is not yet "unavailable").
    settled: AtomicBool,
}

fn discovery() -> &'static Discovery {
    static D: OnceLock<Arc<Discovery>> = OnceLock::new();
    D.get_or_init(|| {
        let d = Arc::new(Discovery::default());
        let shared = d.clone();
        let started = spawn("projekt-ndi-find", move || discover(&shared));
        if started.is_err() {
            d.settled.store(true, Ordering::Release);
        }
        d
    })
}

fn discover(d: &Discovery) {
    let Ok(lib) = library() else {
        d.settled.store(true, Ordering::Release);
        return;
    };
    let desc = FindCreate { show_local_sources: true, groups: std::ptr::null(), extra_ips: std::ptr::null() };
    // SAFETY: valid descriptor; the instance is used and destroyed on this thread only.
    let finder = unsafe { (lib.find_create_v2)(&desc) };
    if finder.is_null() {
        d.settled.store(true, Ordering::Release);
        return;
    }
    let start = Instant::now();
    loop {
        // SAFETY: valid instance; the returned array stays valid until the next call.
        let names = unsafe {
            (lib.find_wait_for_sources)(finder, 1000);
            let mut n = 0u32;
            let p = (lib.find_get_current_sources)(finder, &mut n);
            if p.is_null() { Vec::new() } else { std::slice::from_raw_parts(p, n as usize).iter().filter_map(|s| text(s.name)).collect() }
        };
        *d.sources.lock().unwrap() = names;
        if start.elapsed() > Duration::from_secs(2) {
            d.settled.store(true, Ordering::Release);
        }
    }
}

fn text(p: *const c_char) -> Option<String> {
    // SAFETY: NDI strings are null terminated.
    (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned())
}

/// NDI sources seen on the network (`MACHINE (Name)`), sorted. Starts the discovery thread on the
/// first call; empty without runtime.
pub fn sources() -> Vec<String> {
    let mut v = discovery().sources.lock().unwrap().clone();
    v.sort();
    v
}

/// True once discovery has searched long enough for an absent source to count as unavailable.
pub fn discovery_settled() -> bool {
    discovery().settled.load(Ordering::Acquire)
}

// ---- Sender ------------------------------------------------------------------------------

/// State of a sender thread.
#[derive(Debug, Clone, Default)]
pub struct SendStatus {
    pub error: Option<String>,
    /// Receivers connected to the source.
    pub connections: u32,
}

/// One NDI source sent by an `output.ndi` node: the frames go to its thread.
pub struct NdiSender {
    pub name: String,
    tx: SyncSender<(Frame, f32)>,
    status: Arc<Mutex<SendStatus>>,
}

impl NdiSender {
    /// Starts the thread that publishes the source `name`.
    pub fn start(name: &str) -> Result<Self, String> {
        let lib = library()?;
        let c_name = CString::new(name.replace('\0', "")).unwrap_or_default();
        let (tx, rx) = sync_channel::<(Frame, f32)>(1);
        let status = Arc::new(Mutex::new(SendStatus::default()));
        let shared = status.clone();
        spawn("projekt-ndi-send", move || send_loop(lib, &c_name, &rx, &shared))?;
        Ok(Self { name: name.to_string(), tx, status })
    }

    pub fn status(&self) -> SendStatus {
        self.status.lock().unwrap().clone()
    }
}

impl Sink for NdiSender {
    fn send(&mut self, frame: Frame, fps: f32) {
        // The thread is still sending the previous frame: this one is dropped.
        if let Err(TrySendError::Disconnected(_)) = self.tx.try_send((frame, fps)) {
            self.status.lock().unwrap().error.get_or_insert_with(|| projekt_i18n::t!("share.error.thread"));
        }
    }
}

fn send_loop(lib: &Library, name: &CStr, rx: &Receiver<(Frame, f32)>, status: &Mutex<SendStatus>) {
    let desc = SendCreate { name: name.as_ptr(), groups: std::ptr::null(), clock_video: false, clock_audio: false };
    // SAFETY: valid descriptor; the instance is used and destroyed on this thread only.
    let sender = unsafe { (lib.send_create)(&desc) };
    if sender.is_null() {
        status.lock().unwrap().error = Some(projekt_i18n::t!("share.ndi.error.send_create", name = name.to_string_lossy()));
        return;
    }
    loop {
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok((frame, fps)) => {
                if frame.complete() && frame.layout != PixelLayout::Yuyv {
                    let video = VideoFrameV2 {
                        xres: frame.width as i32,
                        yres: frame.height as i32,
                        fourcc: if frame.layout == PixelLayout::Bgra { FOURCC_BGRA } else { FOURCC_RGBA },
                        frame_rate_n: (fps * 1000.0).round() as i32,
                        frame_rate_d: 1000,
                        picture_aspect_ratio: 0.0,
                        frame_format_type: FRAME_FORMAT_PROGRESSIVE,
                        timecode: TIMECODE_SYNTHESIZE,
                        data: frame.data.as_ptr().cast_mut(),
                        line_stride_in_bytes: frame.row_bytes() as i32,
                        metadata: std::ptr::null(),
                        timestamp: 0,
                    };
                    // SAFETY: the synchronous v2 call reads the buffer before returning.
                    unsafe { (lib.send_send_video_v2)(sender, &video) };
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        // SAFETY: valid instance, no wait.
        let n = unsafe { (lib.send_get_no_connections)(sender, 0) };
        status.lock().unwrap().connections = n.max(0) as u32;
    }
    // SAFETY: created above, no frame in flight (the sends are synchronous).
    unsafe { (lib.send_destroy)(sender) };
}

// ---- Receiver ----------------------------------------------------------------------------

/// State of a receiver thread.
#[derive(Debug, Clone, Default)]
pub struct ReceiveStatus {
    pub error: Option<String>,
    /// Frames received over the last second.
    pub fps: f32,
}

#[derive(Default)]
struct Received {
    latest: Mutex<Option<Arc<Frame>>>,
    sequence: AtomicU64,
    /// Instant of the last frame, in milliseconds since the receiver started.
    last_ms: AtomicU64,
    status: Mutex<ReceiveStatus>,
}

/// One NDI source received by a `texture.ndi` node. Dropping it stops its thread.
pub struct NdiReceiver {
    pub source: String,
    shared: Arc<Received>,
    stop: Arc<AtomicBool>,
    started: Instant,
}

impl NdiReceiver {
    /// Starts the thread that receives the source `source` (found by name).
    pub fn start(source: &str) -> Result<Self, String> {
        let lib = library()?;
        let c_source = CString::new(source.replace('\0', "")).unwrap_or_default();
        let shared = Arc::new(Received::default());
        let stop = Arc::new(AtomicBool::new(false));
        let (s, st) = (shared.clone(), stop.clone());
        let started = Instant::now();
        spawn("projekt-ndi-recv", move || receive_loop(lib, &c_source, &s, &st, started))?;
        Ok(Self { source: source.to_string(), shared, stop, started })
    }

    /// Number of the last frame received (0: none yet).
    pub fn sequence(&self) -> u64 {
        self.shared.sequence.load(Ordering::Acquire)
    }

    /// Last frame received.
    pub fn latest(&self) -> Option<Arc<Frame>> {
        self.shared.latest.lock().unwrap().clone()
    }

    pub fn status(&self) -> ReceiveStatus {
        self.shared.status.lock().unwrap().clone()
    }

    /// True if a frame arrived during the last second.
    pub fn streaming(&self) -> bool {
        self.sequence() > 0 && (self.started.elapsed().as_millis() as u64).saturating_sub(self.shared.last_ms.load(Ordering::Acquire)) < 1000
    }
}

impl Drop for NdiReceiver {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

/// Frame layout of an NDI FourCC (RGBX / BGRX: opaque), `None` for the others.
fn layout_of(fourcc: u32) -> Option<(PixelLayout, bool)> {
    match fourcc {
        FOURCC_RGBA => Some((PixelLayout::Rgba, false)),
        FOURCC_RGBX => Some((PixelLayout::Rgba, true)),
        FOURCC_BGRA => Some((PixelLayout::Bgra, false)),
        FOURCC_BGRX => Some((PixelLayout::Bgra, true)),
        _ => None,
    }
}

fn receive_loop(lib: &Library, source: &CStr, shared: &Received, stop: &AtomicBool, started: Instant) {
    let recv_name = c"Projekt";
    let desc = RecvCreateV3 {
        source: Source { name: source.as_ptr(), url: std::ptr::null() },
        color_format: RECV_COLOR_RGBX_RGBA,
        bandwidth: RECV_BANDWIDTH_HIGHEST,
        allow_video_fields: false,
        name: recv_name.as_ptr(),
    };
    // SAFETY: valid descriptor; the instance is used and destroyed on this thread only.
    let receiver = unsafe { (lib.recv_create_v3)(&desc) };
    if receiver.is_null() {
        shared.status.lock().unwrap().error = Some(projekt_i18n::t!("share.ndi.error.recv_create", name = source.to_string_lossy()));
        return;
    }
    let mut times: std::collections::VecDeque<Instant> = Default::default();
    while !stop.load(Ordering::Acquire) {
        // SAFETY: an all-zero frame is a valid output structure.
        let mut video: VideoFrameV2 = unsafe { std::mem::zeroed() };
        // SAFETY: valid instance and output; audio and metadata are not requested.
        let kind = unsafe { (lib.recv_capture_v2)(receiver, &mut video, std::ptr::null_mut(), std::ptr::null_mut(), 200) };
        let now = Instant::now();
        if kind == FRAME_TYPE_VIDEO {
            let frame = (|| {
                let (layout, opaque) = layout_of(video.fourcc)?;
                let (w, h) = (u32::try_from(video.xres).ok()?, u32::try_from(video.yres).ok()?);
                let stride = usize::try_from(video.line_stride_in_bytes).ok()?;
                if video.data.is_null() || w == 0 || h == 0 {
                    return None;
                }
                let row = layout.row_bytes(w);
                // SAFETY: NDI gives `yres` rows of `line_stride_in_bytes` bytes.
                let src = unsafe { std::slice::from_raw_parts(video.data, stride * (h as usize - 1) + row) };
                Some(Frame { width: w, height: h, layout, opaque, data: compact_rows(src, row, stride, h as usize)? })
            })();
            // SAFETY: the frame was filled by capture on this instance.
            unsafe { (lib.recv_free_video_v2)(receiver, &video) };
            match frame {
                Some(f) => {
                    *shared.latest.lock().unwrap() = Some(Arc::new(f));
                    shared.last_ms.store(started.elapsed().as_millis() as u64, Ordering::Release);
                    shared.sequence.fetch_add(1, Ordering::AcqRel);
                    times.push_back(now);
                    shared.status.lock().unwrap().error = None;
                }
                None => {
                    shared.status.lock().unwrap().error = Some(projekt_i18n::t!("share.ndi.error.format", fourcc = fourcc_text(video.fourcc)));
                }
            }
        }
        while times.front().is_some_and(|t| now.duration_since(*t) > Duration::from_secs(1)) {
            times.pop_front();
        }
        shared.status.lock().unwrap().fps = times.len() as f32;
    }
    // SAFETY: created above, every frame freed.
    unsafe { (lib.recv_destroy)(receiver) };
}

fn fourcc_text(f: u32) -> String {
    f.to_le_bytes().iter().map(|b| if b.is_ascii_graphic() { *b as char } else { '?' }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_runtime_gives_a_clear_error() {
        let e = load_from(&[PathBuf::from("/nonexistent/projekt-test/libndi.so")]).err().unwrap();
        assert!(e.contains("NDI") && e.contains(LIBRARY_NAME), "{e}");
        assert!(projekt_i18n::missing().is_empty(), "{:?}", projekt_i18n::missing());
        // A library that is not NDI: the missing symbol is named.
        #[cfg(target_os = "linux")]
        {
            let e = load_from(&[PathBuf::from("libc.so.6")]).err().unwrap();
            assert!(e.contains("NDIlib_initialize"), "{e}");
        }
    }

    #[test]
    fn fourcc_codes_and_layouts() {
        assert_eq!(FOURCC_RGBA, 0x4142_4752);
        assert_eq!(fourcc_text(FOURCC_BGRX), "BGRX");
        assert_eq!(layout_of(FOURCC_RGBX), Some((PixelLayout::Rgba, true)));
        assert_eq!(layout_of(FOURCC_BGRA), Some((PixelLayout::Bgra, false)));
        assert_eq!(layout_of(fourcc(b"UYVY")), None);
        // Structure sizes of the SDK (64-bit).
        assert_eq!(std::mem::size_of::<VideoFrameV2>(), 72);
        assert_eq!(std::mem::size_of::<RecvCreateV3>(), 40);
        assert_eq!(std::mem::size_of::<SendCreate>(), 24);
    }

    #[test]
    fn candidates_start_with_the_explicit_variable() {
        let c = candidates();
        assert!(c.iter().any(|p| p.ends_with(LIBRARY_NAME)));
    }
}
