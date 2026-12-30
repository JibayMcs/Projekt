//! Video stream of the portal through libpipewire, loaded at run time (`dlopen`): the binary has
//! no link to it and starts on a machine that does not have it.
//!
//! Only the exported functions of libpipewire-0.3 are used, with the few structures of its
//! stable ABI declared below (`pipewire/stream.h`, `spa/buffer/buffer.h`, `spa/buffer/meta.h`).
//! PipeWire runs on its own thread (`pw_thread_loop`). Its callbacks only keep the newest
//! buffer; the capture thread converts it in [`Feed::poll`], under the lock of that loop.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::os::fd::{IntoRawFd, OwnedFd};
use std::ptr::{null, null_mut};
use std::sync::{Arc, OnceLock};

use super::pod::{self, Pod, VideoFormat, word};
use super::{CursorImage, Feed, Image, Picture};
use crate::screen::to_bgra;

const LIBRARY: &str = "libpipewire-0.3.so.0";

const DIRECTION_INPUT: c_int = 0;
const FLAG_AUTOCONNECT: c_int = 1 << 0;
const FLAG_MAP_BUFFERS: c_int = 1 << 2;
const FLAG_NO_RECONNECT: c_int = 1 << 7;
const STATE_ERROR: c_int = -1;
const STATE_UNCONNECTED: c_int = 0;
const CHUNK_CORRUPTED: i32 = 1;
const HEADER_CORRUPTED: u32 = 2;

#[repr(C)]
struct SpaChunk {
    offset: u32,
    size: u32,
    stride: i32,
    flags: i32,
}

#[repr(C)]
struct SpaData {
    kind: u32,
    flags: u32,
    fd: i64,
    map_offset: u32,
    max_size: u32,
    data: *mut c_void,
    chunk: *mut SpaChunk,
}

#[repr(C)]
struct SpaMeta {
    kind: u32,
    size: u32,
    data: *mut c_void,
}

#[repr(C)]
struct SpaBuffer {
    n_metas: u32,
    n_datas: u32,
    metas: *mut SpaMeta,
    datas: *mut SpaData,
}

/// First field of `pw_buffer`; the others are never read.
#[repr(C)]
struct PwBuffer {
    buffer: *mut SpaBuffer,
}

/// `spa_hook`: 48 bytes owned by PipeWire once registered.
#[repr(C)]
struct SpaHook([usize; 6]);

type Unused = Option<unsafe extern "C" fn()>;

#[repr(C)]
struct StreamEvents {
    version: u32,
    destroy: Unused,
    state_changed: Option<unsafe extern "C" fn(*mut c_void, c_int, c_int, *const c_char)>,
    control_info: Unused,
    io_changed: Unused,
    param_changed: Option<unsafe extern "C" fn(*mut c_void, u32, *const c_void)>,
    add_buffer: Unused,
    remove_buffer: Option<unsafe extern "C" fn(*mut c_void, *mut PwBuffer)>,
    process: Option<unsafe extern "C" fn(*mut c_void)>,
    drained: Unused,
    command: Unused,
    trigger_done: Unused,
}

static EVENTS: StreamEvents = StreamEvents {
    version: 2,
    destroy: None,
    state_changed: Some(on_state),
    control_info: None,
    io_changed: None,
    param_changed: Some(on_param),
    add_buffer: None,
    remove_buffer: Some(on_remove_buffer),
    process: Some(on_process),
    drained: None,
    command: None,
    trigger_done: None,
};

/// Declares the table of functions and loads each of them by its name.
macro_rules! functions {
    ($($name:ident: fn($($arg:ty),*) $(-> $ret:ty)?;)*) => {
        pub struct Library {
            $($name: unsafe extern "C" fn($($arg),*) $(-> $ret)?,)*
            _library: libloading::Library,
        }

        impl Library {
            fn load(file: &str) -> Result<Self, String> {
                let failed = |e: libloading::Error| projekt_i18n::t!("screen.error.pipewire_absent", e = e);
                // SAFETY: loading libpipewire runs its initializers only, and the signatures are
                // those of its headers.
                unsafe {
                    let library = libloading::Library::new(file).map_err(failed)?;
                    Ok(Self {
                        $($name: *library.get(concat!(stringify!($name), "\0").as_bytes()).map_err(failed)?,)*
                        _library: library,
                    })
                }
            }
        }
    };
}

functions! {
    pw_init: fn(*mut c_int, *mut *mut *mut c_char);
    pw_properties_new_string: fn(*const c_char) -> *mut c_void;
    pw_thread_loop_new: fn(*const c_char, *const c_void) -> *mut c_void;
    pw_thread_loop_get_loop: fn(*mut c_void) -> *mut c_void;
    pw_thread_loop_start: fn(*mut c_void) -> c_int;
    pw_thread_loop_stop: fn(*mut c_void);
    pw_thread_loop_lock: fn(*mut c_void);
    pw_thread_loop_unlock: fn(*mut c_void);
    pw_thread_loop_destroy: fn(*mut c_void);
    pw_context_new: fn(*mut c_void, *mut c_void, usize) -> *mut c_void;
    pw_context_connect_fd: fn(*mut c_void, c_int, *mut c_void, usize) -> *mut c_void;
    pw_context_destroy: fn(*mut c_void);
    pw_core_disconnect: fn(*mut c_void) -> c_int;
    pw_stream_new: fn(*mut c_void, *const c_char, *mut c_void) -> *mut c_void;
    pw_stream_add_listener: fn(*mut c_void, *mut SpaHook, *const StreamEvents, *mut c_void);
    pw_stream_connect: fn(*mut c_void, c_int, u32, c_int, *const *const u64, u32) -> c_int;
    pw_stream_update_params: fn(*mut c_void, *const *const u64, u32) -> c_int;
    pw_stream_dequeue_buffer: fn(*mut c_void) -> *mut PwBuffer;
    pw_stream_queue_buffer: fn(*mut c_void, *mut PwBuffer) -> c_int;
    pw_stream_destroy: fn(*mut c_void);
}

/// The library, loaded once and never unloaded. A failure is not remembered: the library may be
/// installed while Projekt runs.
pub fn library() -> Result<&'static Library, String> {
    static LOADED: OnceLock<Library> = OnceLock::new();
    if let Some(l) = LOADED.get() {
        return Ok(l);
    }
    let loaded = Library::load(LIBRARY)?;
    Ok(LOADED.get_or_init(|| {
        // SAFETY: null arguments are allowed, and pw_init counts its calls.
        unsafe { (loaded.pw_init)(null_mut(), null_mut()) };
        loaded
    }))
}

/// State shared with the callbacks; only touched with the loop locked (PipeWire holds the lock
/// while it calls them) or once the loop is stopped.
struct State {
    library: &'static Library,
    stream: *mut c_void,
    format: Option<VideoFormat>,
    /// Newest buffer not converted yet, kept out of the queue.
    held: *mut PwBuffer,
    cursor: CursorState,
    connected: bool,
    /// Why no more images can come.
    cut: Option<String>,
}

#[derive(Default)]
struct CursorState {
    changed: bool,
    visible: bool,
    /// Top-left corner of the image, in pixels of the stream.
    at: (i32, i32),
    image: Option<Arc<CursorImage>>,
}

pub struct PipeWireFeed {
    library: &'static Library,
    thread_loop: *mut c_void,
    context: *mut c_void,
    core: *mut c_void,
    stream: *mut c_void,
    state: *mut State,
    /// Read by PipeWire until the stream is destroyed.
    hook: *mut SpaHook,
}

// SAFETY: the pointers are owned by this value, and every use after the construction goes through
// the lock of the loop.
unsafe impl Send for PipeWireFeed {}

impl PipeWireFeed {
    /// Connects to the node `node` through the connection given by the portal.
    pub fn connect(library: &'static Library, remote: OwnedFd, node: u32) -> Result<Self, String> {
        let failed = |step: &str| projekt_i18n::t!("screen.error.pipewire", e = format!("{step}: {}", std::io::Error::last_os_error()));
        let l = library;
        // SAFETY: calls in the order of the PipeWire documentation; each result is checked, and
        // `Drop` releases whatever was created when a step fails.
        unsafe {
            let thread_loop = (l.pw_thread_loop_new)(c"projekt-pipewire".as_ptr(), null());
            if thread_loop.is_null() {
                return Err(failed("pw_thread_loop_new"));
            }
            let state = Box::into_raw(Box::new(State {
                library,
                stream: null_mut(),
                format: None,
                held: null_mut(),
                cursor: CursorState::default(),
                connected: false,
                cut: None,
            }));
            let hook = Box::into_raw(Box::new(SpaHook([0; 6])));
            let mut feed = Self { library, thread_loop, context: null_mut(), core: null_mut(), stream: null_mut(), state, hook };
            feed.context = (l.pw_context_new)((l.pw_thread_loop_get_loop)(thread_loop), null_mut(), 0);
            if feed.context.is_null() {
                return Err(failed("pw_context_new"));
            }
            if (l.pw_thread_loop_start)(thread_loop) < 0 {
                return Err(failed("pw_thread_loop_start"));
            }
            (l.pw_thread_loop_lock)(thread_loop);
            let connected = feed.connect_locked(remote, node);
            (l.pw_thread_loop_unlock)(thread_loop);
            connected.map_err(failed)?;
            Ok(feed)
        }
    }

    /// # Safety
    /// The loop must be locked.
    unsafe fn connect_locked(&mut self, remote: OwnedFd, node: u32) -> Result<(), &'static str> {
        let l = self.library;
        unsafe {
            // The descriptor is handed over to PipeWire.
            self.core = (l.pw_context_connect_fd)(self.context, remote.into_raw_fd(), null_mut(), 0);
            if self.core.is_null() {
                return Err("pw_context_connect_fd");
            }
            let properties = (l.pw_properties_new_string)(c"media.type=Video media.category=Capture media.role=Screen".as_ptr());
            self.stream = (l.pw_stream_new)(self.core, c"projekt-screen-capture".as_ptr(), properties);
            if self.stream.is_null() {
                return Err("pw_stream_new");
            }
            (*self.state).stream = self.stream;
            (l.pw_stream_add_listener)(self.stream, self.hook, &EVENTS, self.state.cast());
            let format = pod::offered_format();
            // The node given by the portal is the only one visible on this connection. Never
            // moved to another source when it goes away.
            let flags = FLAG_AUTOCONNECT | FLAG_MAP_BUFFERS | FLAG_NO_RECONNECT;
            if (l.pw_stream_connect)(self.stream, DIRECTION_INPUT, node, flags, &format.as_ptr(), 1) < 0 {
                return Err("pw_stream_connect");
            }
        }
        Ok(())
    }
}

impl Drop for PipeWireFeed {
    fn drop(&mut self) {
        let l = self.library;
        // SAFETY: once the loop is stopped nothing else runs; destroying the stream still calls
        // `on_remove_buffer`, so the state is freed last.
        unsafe {
            (l.pw_thread_loop_stop)(self.thread_loop);
            if !self.stream.is_null() {
                (l.pw_stream_destroy)(self.stream);
            }
            if !self.core.is_null() {
                (l.pw_core_disconnect)(self.core);
            }
            if !self.context.is_null() {
                (l.pw_context_destroy)(self.context);
            }
            (l.pw_thread_loop_destroy)(self.thread_loop);
            drop(Box::from_raw(self.hook));
            drop(Box::from_raw(self.state));
        }
    }
}

impl Feed for PipeWireFeed {
    fn poll(&mut self, picture: &mut Picture) -> Result<(), String> {
        let l = self.library;
        // SAFETY: the state and the held buffer are only read with the loop locked.
        unsafe {
            (l.pw_thread_loop_lock)(self.thread_loop);
            let state = &mut *self.state;
            let result = match &state.cut {
                Some(e) => Err(e.clone()),
                None => state.update(picture),
            };
            (l.pw_thread_loop_unlock)(self.thread_loop);
            result
        }
    }
}

impl State {
    /// Converts the held buffer, if any, and gives it back to the compositor.
    ///
    /// # Safety
    /// The loop must be locked.
    unsafe fn update(&mut self, picture: &mut Picture) -> Result<(), String> {
        if std::mem::take(&mut self.cursor.changed) {
            picture.cursor = self.cursor.image.clone().filter(|_| self.cursor.visible);
            picture.cursor_at = self.cursor.at;
            picture.cursor_serial += 1;
        }
        let held = std::mem::replace(&mut self.held, null_mut());
        if held.is_null() {
            return Ok(());
        }
        // SAFETY: `held` was dequeued, not removed since, and `on_process` checked its data.
        let image = unsafe {
            let buffer = &*(*held).buffer;
            let image = self.format.and_then(|f| read_image(buffer, f));
            (self.library.pw_stream_queue_buffer)(self.stream, held);
            image
        };
        // A frame that does not fit its own description is skipped, the previous one stays.
        if let Some(image) = image {
            picture.image = Some(Arc::new(image));
            picture.image_serial += 1;
        }
        Ok(())
    }

    fn release_held(&mut self) {
        let held = std::mem::replace(&mut self.held, null_mut());
        if !held.is_null() {
            // SAFETY: a held buffer belongs to the stream, and the loop is locked.
            unsafe { (self.library.pw_stream_queue_buffer)(self.stream, held) };
        }
    }

    fn cut(&mut self, reason: String) {
        self.cut.get_or_insert(reason);
    }
}

unsafe extern "C" fn on_state(data: *mut c_void, _old: c_int, new: c_int, error: *const c_char) {
    // SAFETY: `data` is the state given to `pw_stream_add_listener`, called with the loop locked.
    let state = unsafe { &mut *data.cast::<State>() };
    match new {
        STATE_ERROR => {
            let detail = if error.is_null() { "?".into() } else { unsafe { CStr::from_ptr(error) }.to_string_lossy().into_owned() };
            state.cut(projekt_i18n::t!("screen.error.pipewire", e = detail));
        }
        STATE_UNCONNECTED if state.connected => state.cut(projekt_i18n::t!("screen.error.portal_closed")),
        STATE_UNCONNECTED => {}
        _ => state.connected = true,
    }
}

unsafe extern "C" fn on_param(data: *mut c_void, id: u32, param: *const c_void) {
    if id != pod::PARAM_FORMAT {
        return;
    }
    // SAFETY: as in `on_state`; `param` is null or a whole pod.
    unsafe {
        let state = &mut *data.cast::<State>();
        // Buffers of the previous format must not be read with the new size.
        state.release_held();
        state.format = None;
        if param.is_null() {
            return;
        }
        let size = param.cast::<u32>().read() as usize + 8;
        state.format = pod::parse_format(std::slice::from_raw_parts(param.cast(), size));
        if state.format.is_none() {
            state.cut(projekt_i18n::t!("screen.error.pipewire_format"));
            return;
        }
        let (library, stream) = (state.library, state.stream);
        let params = pod::wanted_params();
        let pointers: Vec<*const u64> = params.iter().map(Pod::as_ptr).collect();
        (library.pw_stream_update_params)(stream, pointers.as_ptr(), pointers.len() as u32);
    }
}

unsafe extern "C" fn on_remove_buffer(data: *mut c_void, buffer: *mut PwBuffer) {
    // SAFETY: as in `on_state`.
    let state = unsafe { &mut *data.cast::<State>() };
    if state.held == buffer {
        state.held = null_mut();
    }
}

unsafe extern "C" fn on_process(data: *mut c_void) {
    // SAFETY: as in `on_state`; dequeued buffers are valid until they are queued again or removed.
    unsafe {
        let state = &mut *data.cast::<State>();
        loop {
            let dequeued = (state.library.pw_stream_dequeue_buffer)(state.stream);
            if dequeued.is_null() {
                return;
            }
            let buffer = &*(*dequeued).buffer;
            read_cursor(buffer, &mut state.cursor);
            if has_image(buffer) {
                state.release_held();
                state.held = dequeued;
            } else {
                (state.library.pw_stream_queue_buffer)(state.stream, dequeued);
            }
        }
    }
}

/// Bytes of the metadata `kind`, at least `size` of them.
///
/// # Safety
/// `buffer` must be a valid buffer of PipeWire.
unsafe fn meta(buffer: &SpaBuffer, kind: u32, size: usize) -> Option<&[u8]> {
    if buffer.n_metas == 0 || buffer.metas.is_null() {
        return None;
    }
    let metas = unsafe { std::slice::from_raw_parts(buffer.metas, buffer.n_metas as usize) };
    let m = metas.iter().find(|m| m.kind == kind && !m.data.is_null() && m.size as usize >= size)?;
    Some(unsafe { std::slice::from_raw_parts(m.data.cast(), m.size as usize) })
}

/// First block of the buffer, when it is mapped memory.
///
/// # Safety
/// `buffer` must be a valid buffer of PipeWire.
unsafe fn mapped(buffer: &SpaBuffer) -> Option<(&[u8], &SpaChunk)> {
    if buffer.n_datas == 0 || buffer.datas.is_null() {
        return None;
    }
    let data = unsafe { &*buffer.datas };
    if data.data.is_null() || data.chunk.is_null() {
        return None;
    }
    Some(unsafe { (std::slice::from_raw_parts(data.data.cast(), data.max_size as usize), &*data.chunk) })
}

/// False for the buffers that only carry a cursor move (empty or marked as corrupted).
///
/// # Safety
/// `buffer` must be a valid buffer of PipeWire.
unsafe fn has_image(buffer: &SpaBuffer) -> bool {
    let header = unsafe { meta(buffer, pod::META_HEADER, pod::HEADER_SIZE) };
    if header.and_then(|h| word(h, 0)).is_some_and(|flags| flags & HEADER_CORRUPTED != 0) {
        return false;
    }
    unsafe { mapped(buffer) }.is_some_and(|(_, chunk)| chunk.size > 0 && chunk.flags & CHUNK_CORRUPTED == 0)
}

/// Image of a buffer as packed BGRA: rows of `stride` bytes, cropped to the useful part (windows
/// are often sent in a larger buffer). `None` when the buffer is too small for its format.
///
/// # Safety
/// `buffer` must be a valid buffer of PipeWire.
unsafe fn read_image(buffer: &SpaBuffer, format: VideoFormat) -> Option<Image> {
    let (bytes, chunk) = unsafe { mapped(buffer) }?;
    let stride = match chunk.stride {
        0 => format.width as usize * 4,
        s => usize::try_from(s).ok()?,
    };
    if stride < format.width as usize * 4 {
        return None;
    }
    let crop = unsafe { meta(buffer, pod::META_VIDEO_CROP, pod::REGION_SIZE) }.and_then(|m| {
        let (x, y, w, h) = (word(m, 0)?, word(m, 4)?, word(m, 8)?, word(m, 12)?);
        let inside = w > 0 && h > 0 && x.checked_add(w)? <= format.width && y.checked_add(h)? <= format.height;
        inside.then_some((x, y, w, h))
    });
    let (x, y, width, height) = crop.unwrap_or((0, 0, format.width, format.height));
    let start = (chunk.offset as usize).checked_add(y as usize * stride + x as usize * 4)?;
    let data = to_bgra(bytes.get(start..)?, width, height, stride, format.pixels.layout())?;
    Some(Image { width, height, data })
}

/// Follows the cursor metadata (`spa_meta_cursor`): position at each buffer, image when it changes.
///
/// # Safety
/// `buffer` must be a valid buffer of PipeWire.
unsafe fn read_cursor(buffer: &SpaBuffer, cursor: &mut CursorState) {
    let Some(m) = (unsafe { meta(buffer, pod::META_CURSOR, pod::CURSOR_SIZE) }) else { return };
    let int = |at: usize| word(m, at).unwrap_or(0) as i32;
    let before = (cursor.visible, cursor.at);
    // Identifier 0: no cursor on this source.
    cursor.visible = int(0) != 0;
    if cursor.visible {
        let bitmap = int(24) as usize;
        if bitmap >= pod::CURSOR_SIZE {
            cursor.image = read_cursor_image(m, bitmap).map(Arc::new);
            cursor.changed = true;
        }
        cursor.at = (int(8).saturating_sub(int(16)), int(12).saturating_sub(int(20)));
    }
    cursor.changed |= before != (cursor.visible, cursor.at);
}

/// Cursor image (`spa_meta_bitmap` at byte `at`), premultiplied, as ARGB words. `None` for an
/// empty image (hidden cursor) or an unknown format.
fn read_cursor_image(meta: &[u8], at: usize) -> Option<CursorImage> {
    let field = |n: usize| word(meta, at.checked_add(n * 4)?);
    let (format, width, height, stride, offset) = (field(0)?, field(1)?, field(2)?, field(3)? as i32, field(4)? as usize);
    if width == 0 || height == 0 || width > 1024 || height > 1024 || offset < pod::BITMAP_SIZE {
        return None;
    }
    let format = pod::PixelFormat::from_spa_id(format)?;
    let stride = if stride == 0 { width as usize * 4 } else { usize::try_from(stride).ok()? };
    let mut argb = Vec::with_capacity((width * height) as usize);
    for y in 0..height as usize {
        let start = at.checked_add(offset)?.checked_add(y.checked_mul(stride)?)?;
        for p in meta.get(start..start.checked_add(width as usize * 4)?)?.as_chunks::<4>().0 {
            let [r, g, b, a] = match format {
                pod::PixelFormat::Bgra => [p[2], p[1], p[0], p[3]],
                pod::PixelFormat::Bgrx => [p[2], p[1], p[0], 255],
                pod::PixelFormat::Rgba => *p,
                pod::PixelFormat::Rgbx => [p[0], p[1], p[2], 255],
            };
            argb.push(u32::from_be_bytes([a, r, g, b]));
        }
    }
    Some(CursorImage { width, height, argb })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pod::PixelFormat;

    /// Calls `check` with a buffer of PipeWire holding `bytes` and `metas`.
    fn with_buffer(bytes: &mut [u8], mut chunk: SpaChunk, metas: &mut [(u32, Vec<u32>)], check: impl FnOnce(&SpaBuffer)) {
        let mut data = SpaData {
            kind: 2,
            flags: 0,
            fd: -1,
            map_offset: 0,
            max_size: bytes.len() as u32,
            data: bytes.as_mut_ptr().cast(),
            chunk: &mut chunk,
        };
        let mut list: Vec<SpaMeta> =
            metas.iter_mut().map(|(kind, words)| SpaMeta { kind: *kind, size: words.len() as u32 * 4, data: words.as_mut_ptr().cast() }).collect();
        check(&SpaBuffer { n_metas: list.len() as u32, n_datas: 1, metas: list.as_mut_ptr(), datas: &mut data });
    }

    fn chunk(size: u32, stride: i32) -> SpaChunk {
        SpaChunk { offset: 0, size, stride, flags: 0 }
    }

    #[test]
    fn structures_match_the_abi() {
        assert_eq!(size_of::<SpaBuffer>(), 24);
        assert_eq!(size_of::<SpaData>(), 40);
        assert_eq!(size_of::<SpaMeta>(), 16);
        assert_eq!(size_of::<SpaChunk>(), 16);
        assert_eq!(size_of::<SpaHook>(), 48);
        assert_eq!(size_of::<StreamEvents>(), 12 * size_of::<usize>());
    }

    #[test]
    fn missing_library_is_a_readable_error() {
        let e = Library::load("libprojekt-test-absent.so.0").err().expect("no such library");
        assert!(e.contains("libprojekt-test-absent"), "{e}");
        // A library without the functions of PipeWire is refused too.
        assert!(Library::load("libc.so.6").is_err());
    }

    #[test]
    fn every_format_becomes_bgra_with_padded_rows() {
        for pixels in PixelFormat::ALL {
            let (first, last) = if matches!(pixels, PixelFormat::Bgrx | PixelFormat::Bgra) { (10, 30) } else { (30, 10) };
            // 2 x 2 in rows of 12 bytes: blue 10, green 20, red 30.
            let row = [first, 20, last, 0, first, 20, last, 7, 99, 99, 99, 99];
            let mut bytes = [row, row].concat();
            with_buffer(&mut bytes, chunk(24, 12), &mut [], |b| {
                let image = unsafe { read_image(b, VideoFormat { pixels, width: 2, height: 2 }) }.unwrap();
                assert_eq!((image.width, image.height), (2, 2));
                assert_eq!(image.data, [10, 20, 30, 255].repeat(4), "{pixels:?}");
            });
        }
    }

    #[test]
    fn cropped_window_and_invalid_sizes() {
        let format = VideoFormat { pixels: PixelFormat::Bgrx, width: 4, height: 3 };
        let mut bytes: Vec<u8> = (0..48).collect();
        with_buffer(&mut bytes, chunk(48, 0), &mut [(pod::META_VIDEO_CROP, vec![1, 1, 2, 1])], |b| {
            let image = unsafe { read_image(b, format) }.unwrap();
            assert_eq!((image.width, image.height), (2, 1));
            assert_eq!(image.data, [20, 21, 22, 255, 24, 25, 26, 255]);
        });
        // A crop outside the image is ignored.
        with_buffer(&mut bytes, chunk(48, 16), &mut [(pod::META_VIDEO_CROP, vec![3, 0, 2, 1])], |b| {
            assert_eq!(unsafe { read_image(b, format) }.unwrap().width, 4);
        });
        // The format announces more than the memory holds, or the rows are too short.
        with_buffer(&mut bytes, chunk(48, 16), &mut [], |b| {
            assert!(unsafe { read_image(b, VideoFormat { height: 4, ..format }) }.is_none());
        });
        for stride in [8, -16] {
            with_buffer(&mut bytes, chunk(48, stride), &mut [], |b| assert!(unsafe { read_image(b, format) }.is_none()));
        }
    }

    #[test]
    fn buffers_without_an_image_are_recognized() {
        let mut bytes = vec![0; 16];
        with_buffer(&mut bytes, chunk(16, 8), &mut [], |b| assert!(unsafe { has_image(b) }));
        with_buffer(&mut bytes, chunk(0, 8), &mut [], |b| assert!(!unsafe { has_image(b) }));
        let corrupted = SpaChunk { flags: CHUNK_CORRUPTED, ..chunk(16, 8) };
        with_buffer(&mut bytes, corrupted, &mut [], |b| assert!(!unsafe { has_image(b) }));
        let mut header = [(pod::META_HEADER, vec![HEADER_CORRUPTED, 0, 0, 0, 0, 0, 0, 0])];
        with_buffer(&mut bytes, chunk(16, 8), &mut header, |b| assert!(!unsafe { has_image(b) }));
    }

    #[test]
    fn cursor_moves_and_changes_image() {
        let mut state = CursorState::default();
        let read = |words: Vec<u32>, state: &mut CursorState| {
            with_buffer(&mut [0; 4], chunk(0, 0), &mut [(pod::META_CURSOR, words)], |b| unsafe { read_cursor(b, state) });
        };
        // id, flags, position, hotspot, bitmap at 28; bitmap: RGBA, 1 x 1, stride 4, pixels at 20.
        let pixel = u32::from_ne_bytes([1, 2, 3, 128]);
        read(vec![1, 0, 50, 40, 5, 4, 28, 11, 1, 1, 4, 20, pixel], &mut state);
        assert!(state.changed && state.visible);
        assert_eq!(state.at, (45, 36), "position minus hotspot");
        assert_eq!(state.image.as_ref().unwrap().argb, [0x8001_0203]);
        // Same place, no new image: nothing changed.
        state.changed = false;
        read(vec![1, 0, 50, 40, 5, 4, 0], &mut state);
        assert!(!state.changed && state.image.is_some());
        // The cursor leaves the source.
        read(vec![0, 0, 0, 0, 0, 0, 0], &mut state);
        assert!(state.changed && !state.visible);
        // Damaged bitmap (pixels past the end): no image, no panic.
        read(vec![1, 0, 0, 0, 0, 0, 28, 11, 64, 64, 256, 20, pixel], &mut state);
        assert!(state.image.is_none());
    }
}
