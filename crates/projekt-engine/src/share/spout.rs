//! Spout (Windows only): senders and receivers compatible with Spout 2 applications
//! (Resolume, TouchDesigner, OBS with the Spout plugin...).
//!
//! wgpu renders with DX12 or Vulkan while Spout shares DX11 textures, and wgpu offers no safe
//! way to share its textures with DX11. Projekt therefore owns a small D3D11 device on the
//! Spout thread: a sender fills a real DX11 shared texture (legacy shared handle, BGRA8, the
//! Spout format) from the pixels read back asynchronously from wgpu, a receiver copies the
//! sender's shared texture into a staging texture and reads it on the CPU. Other Spout
//! applications see a normal GPU sender; the cost is one CPU round trip per frame.
//!
//! The Spout protocol: the list of senders lives in the shared memory `SpoutSenderNames`
//! (slots of 256 bytes, ended by an empty slot), each sender publishes a 280-byte
//! `SharedTextureInfo` in the shared memory named after it (shared handle, width, height,
//! DXGI format), each shared memory is guarded by the mutex `<name>_mutex`, and the texture by
//! `<sender>_SpoutAccessMutex`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use super::output::Sink;
use super::pixels::Frame;

/// State of a sender or receiver thread.
#[derive(Debug, Clone, Default)]
pub struct SpoutStatus {
    pub error: Option<String>,
    /// Frames sent or received over the last second.
    pub fps: f32,
}

#[derive(Default)]
struct Shared {
    latest: Mutex<Option<Arc<Frame>>>,
    sequence: AtomicU64,
    last_ms: AtomicU64,
    status: Mutex<SpoutStatus>,
}

fn spawn(name: &str, f: impl FnOnce() + Send + 'static) -> Result<(), String> {
    std::thread::Builder::new().name(name.into()).spawn(f).map(|_| ()).map_err(|_| projekt_i18n::t!("share.error.thread"))
}

/// Error of the Spout nodes outside Windows.
pub fn unsupported() -> String {
    projekt_i18n::t!("share.spout.error.windows_only")
}

/// True where Spout exists (Windows).
pub const AVAILABLE: bool = cfg!(windows);

/// Spout senders running on this machine (empty outside Windows). Read by a background thread,
/// refreshed every half second: this call never waits.
pub fn senders() -> Vec<String> {
    static LIST: OnceLock<Arc<Mutex<Vec<String>>>> = OnceLock::new();
    let list = LIST.get_or_init(|| {
        let l = Arc::new(Mutex::new(Vec::new()));
        if AVAILABLE {
            let shared = l.clone();
            let _ = spawn("projekt-spout-list", move || {
                loop {
                    let names = imp::sender_names();
                    *shared.lock().unwrap() = names;
                    std::thread::sleep(Duration::from_millis(500));
                }
            });
        }
        l
    });
    let mut v = list.lock().unwrap().clone();
    v.sort();
    v
}

/// One Spout sender published by an `output.spout` node.
pub struct SpoutSender {
    pub name: String,
    tx: SyncSender<Frame>,
    shared: Arc<Shared>,
}

impl SpoutSender {
    pub fn start(name: &str) -> Result<Self, String> {
        if !AVAILABLE {
            return Err(unsupported());
        }
        let name = imp::sender_name(name);
        let (tx, rx) = sync_channel::<Frame>(1);
        let shared = Arc::new(Shared::default());
        let s = shared.clone();
        let n = name.clone();
        spawn("projekt-spout-send", move || imp::send_loop(&n, &rx, &s))?;
        Ok(Self { name, tx, shared })
    }

    pub fn status(&self) -> SpoutStatus {
        self.shared.status.lock().unwrap().clone()
    }
}

impl Sink for SpoutSender {
    fn send(&mut self, frame: Frame, _fps: f32) {
        if let Err(TrySendError::Disconnected(_)) = self.tx.try_send(frame) {
            self.shared.status.lock().unwrap().error.get_or_insert_with(|| projekt_i18n::t!("share.error.thread"));
        }
    }
}

/// One Spout sender received by a `texture.spout` node. Dropping it stops its thread.
pub struct SpoutReceiver {
    pub sender: String,
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
    started: Instant,
}

impl SpoutReceiver {
    pub fn start(sender: &str) -> Result<Self, String> {
        if !AVAILABLE {
            return Err(unsupported());
        }
        let shared = Arc::new(Shared::default());
        let stop = Arc::new(AtomicBool::new(false));
        let (s, st) = (shared.clone(), stop.clone());
        let started = Instant::now();
        let name = sender.to_string();
        spawn("projekt-spout-recv", move || imp::receive_loop(&name, &s, &st, started))?;
        Ok(Self { sender: sender.to_string(), shared, stop, started })
    }

    pub fn sequence(&self) -> u64 {
        self.shared.sequence.load(Ordering::Acquire)
    }

    pub fn latest(&self) -> Option<Arc<Frame>> {
        self.shared.latest.lock().unwrap().clone()
    }

    pub fn status(&self) -> SpoutStatus {
        self.shared.status.lock().unwrap().clone()
    }

    /// True if a frame arrived during the last second.
    pub fn streaming(&self) -> bool {
        self.sequence() > 0 && (self.started.elapsed().as_millis() as u64).saturating_sub(self.shared.last_ms.load(Ordering::Acquire)) < 1000
    }
}

impl Drop for SpoutReceiver {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

/// Instants of the last second, for the measured rate.
#[cfg_attr(not(windows), allow(dead_code))]
fn count_rate(times: &mut std::collections::VecDeque<Instant>, now: Instant, new: bool) -> f32 {
    if new {
        times.push_back(now);
    }
    while times.front().is_some_and(|t| now.duration_since(*t) > Duration::from_secs(1)) {
        times.pop_front();
    }
    times.len() as f32
}

/// Name slots of the Spout list: names up to the first empty slot.
pub fn parse_names(bytes: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    for slot in bytes.chunks(imp_consts::NAME_LEN) {
        let end = slot.iter().position(|b| *b == 0).unwrap_or(slot.len());
        if end == 0 {
            break;
        }
        out.push(String::from_utf8_lossy(&slot[..end]).into_owned());
    }
    out
}

/// The list written back: one slot per name, then an empty slot (if it fits).
pub fn write_names(names: &[String], capacity: usize) -> Vec<u8> {
    let mut out = vec![0u8; capacity];
    for (i, n) in names.iter().enumerate() {
        let start = i * imp_consts::NAME_LEN;
        if start + imp_consts::NAME_LEN > capacity {
            break;
        }
        let b = n.as_bytes();
        let len = b.len().min(imp_consts::NAME_LEN - 1);
        out[start..start + len].copy_from_slice(&b[..len]);
    }
    out
}

/// Layout of a `SharedTextureInfo`: (shared handle, width, height, DXGI format).
pub fn parse_info(bytes: &[u8]) -> Option<(u32, u32, u32, u32)> {
    let word = |i: usize| bytes.get(i * 4..i * 4 + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    Some((word(0)?, word(1)?, word(2)?, word(3)?))
}

/// The 280 bytes of a `SharedTextureInfo`.
pub fn write_info(handle: u32, width: u32, height: u32, format: u32, description: &str) -> Vec<u8> {
    let mut out = vec![0u8; imp_consts::INFO_SIZE];
    for (i, w) in [handle, width, height, format, 0].iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    let d = description.as_bytes();
    let len = d.len().min(255);
    out[20..20 + len].copy_from_slice(&d[..len]);
    out
}

#[cfg_attr(not(windows), allow(dead_code))]
mod imp_consts {
    pub const NAME_LEN: usize = 256;
    pub const MAX_SENDERS: usize = 64;
    pub const INFO_SIZE: usize = 280;
    pub const DXGI_FORMAT_R8G8B8A8_UNORM: u32 = 28;
    pub const DXGI_FORMAT_R8G8B8A8_UNORM_SRGB: u32 = 29;
    pub const DXGI_FORMAT_B8G8R8A8_UNORM: u32 = 87;
    pub const DXGI_FORMAT_B8G8R8X8_UNORM: u32 = 88;
    pub const DXGI_FORMAT_B8G8R8A8_UNORM_SRGB: u32 = 91;
}

/// Layout of a DXGI format read by the receiver, `None` for the formats not handled.
pub fn layout_of(format: u32) -> Option<(super::PixelLayout, bool)> {
    use super::PixelLayout::*;
    use imp_consts::*;
    match format {
        DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => Some((Rgba, false)),
        DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => Some((Bgra, false)),
        DXGI_FORMAT_B8G8R8X8_UNORM => Some((Bgra, true)),
        _ => None,
    }
}

#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn sender_names() -> Vec<String> {
        Vec::new()
    }
    pub fn sender_name(name: &str) -> String {
        name.to_string()
    }
    pub fn send_loop(_: &str, _: &std::sync::mpsc::Receiver<Frame>, s: &Shared) {
        s.status.lock().unwrap().error = Some(unsupported());
    }
    pub fn receive_loop(_: &str, s: &Shared, _: &AtomicBool, _: Instant) {
        s.status.lock().unwrap().error = Some(unsupported());
    }
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::sync::mpsc::{Receiver, RecvTimeoutError};

    use windows::Win32::Foundation::{CloseHandle, HANDLE, HMODULE, INVALID_HANDLE_VALUE, WAIT_ABANDONED, WAIT_OBJECT_0};
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT, DXGI_SAMPLE_DESC};
    use windows::Win32::Graphics::Dxgi::IDXGIResource;
    use windows::Win32::System::Memory::*;
    use windows::Win32::System::Threading::{CreateMutexW, MUTEX_MODIFY_STATE, OpenMutexW, ReleaseMutex, SYNCHRONIZATION_SYNCHRONIZE, WaitForSingleObject};
    use windows::core::{Interface, PCWSTR};

    use super::imp_consts::*;
    use super::*;
    use crate::share::pixels::{PixelLayout, compact_rows, swap_red_blue};

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// A named mutex, released on drop of the guard.
    struct NamedMutex(HANDLE);

    impl NamedMutex {
        fn create(name: &str) -> Option<Self> {
            let w = wide(name);
            // SAFETY: valid null-terminated name; an existing mutex is opened.
            unsafe { CreateMutexW(None, false, PCWSTR(w.as_ptr())) }.ok().map(Self)
        }
        fn open(name: &str) -> Option<Self> {
            let w = wide(name);
            // SAFETY: valid null-terminated name.
            unsafe { OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE | MUTEX_MODIFY_STATE, false, PCWSTR(w.as_ptr())) }.ok().map(Self)
        }
        /// Waits at most `ms` milliseconds; true if acquired.
        fn lock(&self, ms: u32) -> bool {
            // SAFETY: valid handle.
            let r = unsafe { WaitForSingleObject(self.0, ms) };
            r == WAIT_OBJECT_0 || r == WAIT_ABANDONED
        }
        fn unlock(&self) {
            // SAFETY: held by this thread (after a successful `lock`).
            let _ = unsafe { ReleaseMutex(self.0) };
        }
    }

    impl Drop for NamedMutex {
        fn drop(&mut self) {
            // SAFETY: handle owned by this value.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }

    /// A named shared memory and its `<name>_mutex`.
    struct SharedMemory {
        handle: HANDLE,
        view: MEMORY_MAPPED_VIEW_ADDRESS,
        size: usize,
        mutex: Option<NamedMutex>,
    }

    impl SharedMemory {
        /// Creates the memory (or opens it if it exists).
        fn create(name: &str, size: usize) -> Option<Self> {
            let w = wide(name);
            // SAFETY: page-file backed mapping with a valid name.
            let handle = unsafe { CreateFileMappingW(INVALID_HANDLE_VALUE, None, PAGE_READWRITE, 0, size as u32, PCWSTR(w.as_ptr())) }.ok()?;
            Self::map(handle, name)
        }

        fn open(name: &str) -> Option<Self> {
            let w = wide(name);
            // SAFETY: valid null-terminated name.
            let handle = unsafe { OpenFileMappingW(FILE_MAP_ALL_ACCESS.0, false, PCWSTR(w.as_ptr())) }.ok()?;
            Self::map(handle, name)
        }

        fn map(handle: HANDLE, name: &str) -> Option<Self> {
            // SAFETY: valid mapping handle; the whole section is mapped.
            let view = unsafe { MapViewOfFile(handle, FILE_MAP_ALL_ACCESS, 0, 0, 0) };
            if view.Value.is_null() {
                // SAFETY: handle owned here.
                let _ = unsafe { CloseHandle(handle) };
                return None;
            }
            let mut info = MEMORY_BASIC_INFORMATION::default();
            // SAFETY: valid view address and output structure.
            let n = unsafe { VirtualQuery(Some(view.Value), &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>()) };
            let size = if n == 0 { 0 } else { info.RegionSize };
            Some(Self { handle, view, size, mutex: NamedMutex::create(&format!("{name}_mutex")) })
        }

        fn bytes(&self) -> &mut [u8] {
            // SAFETY: the view maps `size` bytes for the life of this value.
            unsafe { std::slice::from_raw_parts_mut(self.view.Value.cast::<u8>(), self.size) }
        }

        /// Runs `f` with the memory locked by its mutex (or unlocked if the mutex is missing).
        fn with<R>(&self, f: impl FnOnce(&mut [u8]) -> R) -> R {
            let locked = self.mutex.as_ref().is_some_and(|m| m.lock(67));
            let r = f(self.bytes());
            if locked {
                self.mutex.as_ref().unwrap().unlock();
            }
            r
        }
    }

    impl Drop for SharedMemory {
        fn drop(&mut self) {
            // SAFETY: view and handle owned by this value.
            unsafe {
                let _ = UnmapViewOfFile(self.view);
                let _ = CloseHandle(self.handle);
            }
        }
    }

    const NAMES: &str = "SpoutSenderNames";
    const ACTIVE: &str = "ActiveSenderName";

    pub fn sender_names() -> Vec<String> {
        SharedMemory::open(NAMES).map(|m| m.with(|b| parse_names(b))).unwrap_or_default()
    }

    /// The sender name, made unique among the running senders (`Name`, `Name_2`...).
    pub fn sender_name(name: &str) -> String {
        let base: String = name.chars().filter(|c| *c != '\0').take(200).collect();
        let base = if base.trim().is_empty() { "Projekt".to_string() } else { base };
        let taken = sender_names();
        let mut candidate = base.clone();
        let mut i = 2;
        while taken.contains(&candidate) {
            candidate = format!("{base}_{i}");
            i += 1;
        }
        candidate
    }

    fn register(names: &SharedMemory, name: &str) {
        names.with(|b| {
            let mut list = parse_names(b);
            if !list.iter().any(|n| n == name) {
                list.push(name.to_string());
                list.sort();
            }
            let out = write_names(&list, b.len());
            b.copy_from_slice(&out);
        });
    }

    fn unregister(names: &SharedMemory, name: &str) {
        names.with(|b| {
            let list: Vec<String> = parse_names(b).into_iter().filter(|n| n != name).collect();
            let out = write_names(&list, b.len());
            b.copy_from_slice(&out);
        });
    }

    fn device() -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext)> {
        let mut device = None;
        let mut context = None;
        // SAFETY: output pointers valid for the call.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        Ok((device.unwrap(), context.unwrap()))
    }

    fn d3d_error(e: impl std::fmt::Display) -> String {
        projekt_i18n::t!("share.spout.error.d3d11", e = e.to_string())
    }

    struct Texture {
        texture: ID3D11Texture2D,
        width: u32,
        height: u32,
        handle: u32,
    }

    fn shared_texture(device: &ID3D11Device, width: u32, height: u32) -> windows::core::Result<Texture> {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: width,
            Height: height,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT(DXGI_FORMAT_B8G8R8A8_UNORM as i32),
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
            CPUAccessFlags: 0,
            MiscFlags: D3D11_RESOURCE_MISC_SHARED.0 as u32,
        };
        let mut texture = None;
        // SAFETY: valid description and output pointer.
        unsafe { device.CreateTexture2D(&desc, None, Some(&mut texture))? };
        let texture = texture.unwrap();
        // SAFETY: the texture was created shared; legacy shared handles fit in 32 bits.
        let handle = unsafe { texture.cast::<IDXGIResource>()?.GetSharedHandle()? };
        Ok(Texture { texture, width, height, handle: handle.0 as usize as u32 })
    }

    pub fn send_loop(name: &str, rx: &Receiver<Frame>, shared: &Shared) {
        let fail = |e: String| shared.status.lock().unwrap().error = Some(e);
        let (device, context) = match device() {
            Ok(d) => d,
            Err(e) => return fail(d3d_error(e)),
        };
        let Some(names) = SharedMemory::create(NAMES, MAX_SENDERS * NAME_LEN) else {
            return fail(projekt_i18n::t!("share.spout.error.shared_memory", name = NAMES));
        };
        let Some(info) = SharedMemory::create(name, INFO_SIZE) else {
            return fail(projekt_i18n::t!("share.spout.error.shared_memory", name = name));
        };
        let access = NamedMutex::create(&format!("{name}_SpoutAccessMutex"));
        let active = SharedMemory::create(ACTIVE, NAME_LEN);
        let description = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        let mut texture: Option<Texture> = None;
        let mut registered = false;
        let mut times = Default::default();
        loop {
            let frame = match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(f) => Some(f),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            let now = Instant::now();
            if let Some(mut f) = frame.filter(|f| f.complete() && f.layout != PixelLayout::Yuyv) {
                if f.layout == PixelLayout::Rgba {
                    swap_red_blue(&mut f.data);
                }
                if texture.as_ref().is_none_or(|t| (t.width, t.height) != (f.width, f.height)) {
                    match shared_texture(&device, f.width, f.height) {
                        Ok(t) => {
                            let bytes = write_info(t.handle, t.width, t.height, DXGI_FORMAT_B8G8R8A8_UNORM, &description);
                            info.with(|b| {
                                let n = b.len().min(bytes.len());
                                b[..n].copy_from_slice(&bytes[..n]);
                            });
                            texture = Some(t);
                        }
                        Err(e) => {
                            fail(d3d_error(e));
                            continue;
                        }
                    }
                }
                let t = texture.as_ref().unwrap();
                let locked = access.as_ref().is_some_and(|m| m.lock(67));
                // SAFETY: the data holds `height` rows of `width * 4` bytes.
                unsafe {
                    context.UpdateSubresource(&t.texture, 0, None, f.data.as_ptr().cast::<c_void>(), f.width * 4, 0);
                    context.Flush();
                }
                if locked {
                    access.as_ref().unwrap().unlock();
                }
                if !registered {
                    register(&names, name);
                    if let Some(a) = &active {
                        a.with(|b| {
                            let current = parse_names(&b[..b.len().min(NAME_LEN)]);
                            if current.first().is_none_or(|c| !sender_names().contains(c)) {
                                let out = write_names(&[name.to_string()], b.len().min(NAME_LEN));
                                b[..out.len()].copy_from_slice(&out);
                            }
                        });
                    }
                    registered = true;
                }
                let fps = count_rate(&mut times, now, true);
                let mut s = shared.status.lock().unwrap();
                s.error = None;
                s.fps = fps;
            } else {
                shared.status.lock().unwrap().fps = count_rate(&mut times, now, false);
            }
        }
        if registered {
            unregister(&names, name);
        }
    }

    struct Opened {
        handle: u32,
        staging: ID3D11Texture2D,
        shared: ID3D11Texture2D,
        width: u32,
        height: u32,
        format: u32,
    }

    fn open(device: &ID3D11Device, handle: u32, width: u32, height: u32, format: u32) -> windows::core::Result<Opened> {
        let mut shared: Option<ID3D11Texture2D> = None;
        // SAFETY: the handle comes from the sender's SharedTextureInfo.
        unsafe { device.OpenSharedResource(HANDLE(handle as usize as *mut c_void), &mut shared)? };
        let shared = shared.unwrap();
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: valid output structure.
        unsafe { shared.GetDesc(&mut desc) };
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        desc.MiscFlags = 0;
        desc.MipLevels = 1;
        desc.ArraySize = 1;
        desc.SampleDesc = DXGI_SAMPLE_DESC { Count: 1, Quality: 0 };
        let mut staging = None;
        // SAFETY: valid description and output pointer.
        unsafe { device.CreateTexture2D(&desc, None, Some(&mut staging))? };
        Ok(Opened { handle, staging: staging.unwrap(), shared, width, height, format })
    }

    pub fn receive_loop(name: &str, shared: &Shared, stop: &AtomicBool, started: Instant) {
        let fail = |e: String| shared.status.lock().unwrap().error = Some(e);
        let (device, context) = match device() {
            Ok(d) => d,
            Err(e) => return fail(d3d_error(e)),
        };
        let mut opened: Option<Opened> = None;
        let mut times = Default::default();
        while !stop.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(16));
            let now = Instant::now();
            let info = SharedMemory::open(name).and_then(|m| m.with(|b| parse_info(b)));
            let Some((handle, w, h, format)) = info.filter(|i| i.0 != 0 && i.1 > 0 && i.2 > 0) else {
                opened = None;
                shared.status.lock().unwrap().fps = count_rate(&mut times, now, false);
                continue;
            };
            let Some((layout, opaque)) = layout_of(format) else {
                fail(projekt_i18n::t!("share.spout.error.format", format = format));
                continue;
            };
            if opened.as_ref().is_none_or(|o| (o.handle, o.width, o.height, o.format) != (handle, w, h, format)) {
                match open(&device, handle, w, h, format) {
                    Ok(o) => opened = Some(o),
                    Err(e) => {
                        opened = None;
                        fail(d3d_error(e));
                        continue;
                    }
                }
            }
            let o = opened.as_ref().unwrap();
            let access = NamedMutex::open(&format!("{name}_SpoutAccessMutex"));
            let locked = access.as_ref().is_some_and(|m| m.lock(67));
            // SAFETY: both textures have the same size and format.
            unsafe { context.CopyResource(&o.staging, &o.shared) };
            if locked {
                access.as_ref().unwrap().unlock();
            }
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            // SAFETY: staging texture with CPU read access.
            if let Err(e) = unsafe { context.Map(&o.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)) } {
                fail(d3d_error(e));
                continue;
            }
            let row = layout.row_bytes(w);
            let pitch = mapped.RowPitch as usize;
            // SAFETY: the mapping holds `h` rows of `RowPitch` bytes.
            let src = unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>(), pitch * (h as usize - 1) + row) };
            let data = compact_rows(src, row, pitch, h as usize);
            // SAFETY: mapped above.
            unsafe { context.Unmap(&o.staging, 0) };
            if let Some(data) = data {
                *shared.latest.lock().unwrap() = Some(Arc::new(Frame { width: w, height: h, layout, opaque, data }));
                shared.last_ms.store(started.elapsed().as_millis() as u64, Ordering::Release);
                shared.sequence.fetch_add(1, Ordering::AcqRel);
                let fps = count_rate(&mut times, now, true);
                let mut s = shared.status.lock().unwrap();
                s.error = None;
                s.fps = fps;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sender_list_round_trip() {
        let names = vec!["Projekt".to_string(), "Resolume Arena".to_string()];
        let bytes = write_names(&names, 4 * 256);
        assert_eq!(parse_names(&bytes), names);
        // A list that fills the memory: no terminating slot needed.
        let full = write_names(&names, 2 * 256);
        assert_eq!(parse_names(&full), names);
        assert!(parse_names(&[0u8; 512]).is_empty());
    }

    #[test]
    fn texture_info_layout() {
        let b = write_info(0x1234, 1920, 1080, 87, "C:\\Projekt\\projekt.exe");
        assert_eq!(b.len(), 280);
        assert_eq!(parse_info(&b), Some((0x1234, 1920, 1080, 87)));
        assert_eq!(&b[20..24], b"C:\\P");
        assert_eq!(layout_of(87), Some((crate::share::PixelLayout::Bgra, false)));
        assert_eq!(layout_of(88), Some((crate::share::PixelLayout::Bgra, true)));
        assert_eq!(layout_of(10), None);
    }

    #[cfg(not(windows))]
    #[test]
    fn outside_windows_the_nodes_say_so() {
        let e = SpoutSender::start("Projekt").err().unwrap();
        assert!(e.contains("Windows"), "{e}");
        assert!(SpoutReceiver::start("x").is_err());
        assert!(senders().is_empty());
        assert!(projekt_i18n::missing().is_empty(), "{:?}", projekt_i18n::missing());
    }
}
