//! v4l2loopback output (Linux only): the image becomes a virtual webcam `/dev/videoN` that OBS,
//! a browser or a video call can open.
//!
//! The device is a v4l2loopback node (driver `v4l2 loopback`, created by
//! `modprobe v4l2loopback`). The writer thread sets its format (YUYV, the format every
//! consumer reads) with `VIDIOC_S_FMT` on the output buffer type, then writes each frame with
//! `write()`. The ioctls are written by hand, as in projekt-video's camera capture.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{SyncSender, TrySendError, sync_channel};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use super::output::Sink;
use super::pixels::Frame;

/// A v4l2loopback device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopbackDevice {
    /// `/dev/videoN`
    pub path: String,
    /// Card name given to the module (`card_label`).
    pub name: String,
}

/// State of a writer thread.
#[derive(Debug, Clone, Default)]
pub struct WriterStatus {
    pub error: Option<String>,
    /// Device written, once open.
    pub device: Option<String>,
}

/// True where v4l2loopback exists (Linux).
pub const AVAILABLE: bool = cfg!(target_os = "linux");

/// Error of the node outside Linux.
pub fn unsupported() -> String {
    projekt_i18n::t!("share.v4l2.error.linux_only")
}

fn spawn(name: &str, f: impl FnOnce() + Send + 'static) -> Result<(), String> {
    std::thread::Builder::new().name(name.into()).spawn(f).map(|_| ()).map_err(|_| projekt_i18n::t!("share.error.thread"))
}

/// v4l2loopback devices present, refreshed every two seconds by a background thread (this call
/// never waits; the first call returns an empty list).
pub fn devices() -> Vec<LoopbackDevice> {
    static LIST: OnceLock<Arc<Mutex<Vec<LoopbackDevice>>>> = OnceLock::new();
    let list = LIST.get_or_init(|| {
        let l = Arc::new(Mutex::new(Vec::new()));
        if AVAILABLE {
            let shared = l.clone();
            let _ = spawn("projekt-v4l2-list", move || {
                loop {
                    *shared.lock().unwrap() = imp::scan();
                    std::thread::sleep(Duration::from_secs(2));
                }
            });
        }
        l
    });
    list.lock().unwrap().clone()
}

/// Device asked for by the `device` parameter: a path (`/dev/video10`), a card name, or empty
/// for the first loopback device.
pub fn resolve(wanted: &str, devices: &[LoopbackDevice]) -> Option<LoopbackDevice> {
    let w = wanted.trim();
    if w.is_empty() {
        return devices.first().cloned();
    }
    devices.iter().find(|d| d.path == w || d.name == w).cloned()
}

/// Writer of one `output.v4l2loopback` node.
pub struct LoopbackWriter {
    pub path: String,
    tx: SyncSender<Frame>,
    status: Arc<Mutex<WriterStatus>>,
    stop: Arc<AtomicBool>,
}

impl LoopbackWriter {
    pub fn start(path: &str) -> Result<Self, String> {
        if !AVAILABLE {
            return Err(unsupported());
        }
        let (tx, rx) = sync_channel::<Frame>(1);
        let status = Arc::new(Mutex::new(WriterStatus::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let (s, st, p) = (status.clone(), stop.clone(), path.to_string());
        spawn("projekt-v4l2-write", move || imp::write_loop(&p, &rx, &s, &st))?;
        Ok(Self { path: path.to_string(), tx, status, stop })
    }

    pub fn status(&self) -> WriterStatus {
        self.status.lock().unwrap().clone()
    }
}

impl Drop for LoopbackWriter {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

impl Sink for LoopbackWriter {
    fn send(&mut self, frame: Frame, _fps: f32) {
        if let Err(TrySendError::Disconnected(_)) = self.tx.try_send(frame) {
            self.status.lock().unwrap().error.get_or_insert_with(|| projekt_i18n::t!("share.error.thread"));
        }
    }
}

/// `v4l2_fourcc`.
pub const fn fourcc(s: &[u8; 4]) -> u32 {
    (s[0] as u32) | ((s[1] as u32) << 8) | ((s[2] as u32) << 16) | ((s[3] as u32) << 24)
}

#[cfg(not(target_os = "linux"))]
mod imp {
    use super::*;

    pub fn scan() -> Vec<LoopbackDevice> {
        Vec::new()
    }
    pub fn write_loop(_: &str, _: &std::sync::mpsc::Receiver<Frame>, s: &Mutex<WriterStatus>, _: &AtomicBool) {
        s.lock().unwrap().error = Some(unsupported());
    }
}

#[cfg(target_os = "linux")]
pub(crate) mod imp {
    use std::ffi::CString;
    use std::sync::mpsc::{Receiver, RecvTimeoutError};

    use super::*;
    use crate::share::pixels::PixelLayout;

    const VIDIOC_QUERYCAP: libc::c_ulong = 0x8068_5600;
    const VIDIOC_S_FMT: libc::c_ulong = 0xC0D0_5605;
    const BUF_TYPE_VIDEO_OUTPUT: u32 = 2;
    const CAP_VIDEO_OUTPUT: u32 = 0x0000_0002;
    const CAP_DEVICE_CAPS: u32 = 0x8000_0000;
    const FIELD_NONE: u32 = 1;
    const COLORSPACE_SRGB: u32 = 8;
    pub const PIX_YUYV: u32 = fourcc(b"YUYV");

    /// `struct v4l2_capability` (104 bytes).
    #[repr(C)]
    pub struct Capability {
        pub driver: [u8; 16],
        pub card: [u8; 32],
        pub bus_info: [u8; 32],
        pub version: u32,
        pub capabilities: u32,
        pub device_caps: u32,
        pub reserved: [u32; 3],
    }

    /// `struct v4l2_pix_format`.
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct PixFormat {
        pub width: u32,
        pub height: u32,
        pub pixelformat: u32,
        pub field: u32,
        pub bytesperline: u32,
        pub sizeimage: u32,
        pub colorspace: u32,
        pub priv_: u32,
        pub flags: u32,
        pub ycbcr_enc: u32,
        pub quantization: u32,
        pub xfer_func: u32,
    }

    /// `struct v4l2_format` (208 bytes on 64-bit: the union is 8-byte aligned).
    #[repr(C)]
    pub struct Format {
        pub type_: u32,
        pub fmt: FormatUnion,
    }

    #[repr(C)]
    pub union FormatUnion {
        pub pix: PixFormat,
        pub raw: [u8; 200],
        _align: [u64; 25],
    }

    fn c_text(b: &[u8]) -> String {
        let end = b.iter().position(|c| *c == 0).unwrap_or(b.len());
        String::from_utf8_lossy(&b[..end]).trim().to_string()
    }

    struct Fd(libc::c_int);

    impl Drop for Fd {
        fn drop(&mut self) {
            // SAFETY: descriptor owned by this value.
            unsafe { libc::close(self.0) };
        }
    }

    fn open(path: &str, flags: libc::c_int) -> std::io::Result<Fd> {
        let c = CString::new(path).map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidInput))?;
        // SAFETY: valid null-terminated path.
        let fd = unsafe { libc::open(c.as_ptr(), flags | libc::O_CLOEXEC) };
        if fd < 0 { Err(std::io::Error::last_os_error()) } else { Ok(Fd(fd)) }
    }

    /// Driver and card of a device, if it is a v4l2loopback output.
    fn query(path: &str) -> Option<LoopbackDevice> {
        let fd = open(path, libc::O_RDWR | libc::O_NONBLOCK).ok()?;
        // SAFETY: an all-zero capability is a valid output structure.
        let mut cap: Capability = unsafe { std::mem::zeroed() };
        // SAFETY: valid descriptor and structure of the size encoded in the request.
        if unsafe { libc::ioctl(fd.0, VIDIOC_QUERYCAP, &mut cap) } < 0 {
            return None;
        }
        let caps = if cap.capabilities & CAP_DEVICE_CAPS != 0 { cap.device_caps } else { cap.capabilities };
        let loopback = c_text(&cap.driver).contains("loopback");
        // With `exclusive_caps=1`, a loopback without writer advertises only the output.
        (loopback && (caps & CAP_VIDEO_OUTPUT != 0 || cap.capabilities & CAP_VIDEO_OUTPUT != 0))
            .then(|| LoopbackDevice { path: path.to_string(), name: c_text(&cap.card) })
    }

    pub fn scan() -> Vec<LoopbackDevice> {
        let mut paths: Vec<(u32, String)> = std::fs::read_dir("/dev")
            .map(|it| {
                it.filter_map(|e| e.ok())
                    .filter_map(|e| {
                        let n = e.file_name().to_string_lossy().into_owned();
                        let i: u32 = n.strip_prefix("video")?.parse().ok()?;
                        Some((i, format!("/dev/{n}")))
                    })
                    .collect()
            })
            .unwrap_or_default();
        paths.sort();
        paths.into_iter().filter_map(|(_, p)| query(&p)).collect()
    }

    fn set_format(fd: &Fd, width: u32, height: u32) -> std::io::Result<()> {
        let pix = PixFormat {
            width,
            height,
            pixelformat: PIX_YUYV,
            field: FIELD_NONE,
            bytesperline: width * 2,
            sizeimage: width * height * 2,
            colorspace: COLORSPACE_SRGB,
            ..Default::default()
        };
        let mut f = Format { type_: BUF_TYPE_VIDEO_OUTPUT, fmt: FormatUnion { raw: [0; 200] } };
        f.fmt.pix = pix;
        // SAFETY: valid descriptor and structure of the size encoded in the request.
        if unsafe { libc::ioctl(fd.0, VIDIOC_S_FMT, &mut f) } < 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }

    fn io_error(path: &str, e: &std::io::Error) -> String {
        match e.raw_os_error() {
            Some(libc::EACCES) | Some(libc::EPERM) => projekt_i18n::t!("share.v4l2.error.permission", device = path),
            Some(libc::EBUSY) => projekt_i18n::t!("share.v4l2.error.busy", device = path),
            Some(libc::ENOENT) | Some(libc::ENODEV) => projekt_i18n::t!("share.v4l2.error.missing", device = path),
            _ => projekt_i18n::t!("share.v4l2.error.io", device = path, e = e.to_string()),
        }
    }

    pub fn write_loop(path: &str, rx: &Receiver<Frame>, status: &Mutex<WriterStatus>, stop: &AtomicBool) {
        let fail = |e: String| status.lock().unwrap().error = Some(e);
        if query(path).is_none() {
            return fail(projekt_i18n::t!("share.v4l2.error.not_loopback", device = path));
        }
        let fd = match open(path, libc::O_WRONLY) {
            Ok(fd) => fd,
            Err(e) => return fail(io_error(path, &e)),
        };
        status.lock().unwrap().device = Some(path.to_string());
        let mut size: Option<(u32, u32)> = None;
        while !stop.load(Ordering::Acquire) {
            let frame = match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(f) => f,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break,
            };
            if frame.layout != PixelLayout::Yuyv || !frame.complete() {
                continue;
            }
            if size != Some((frame.width, frame.height)) {
                if let Err(e) = set_format(&fd, frame.width, frame.height) {
                    fail(io_error(path, &e));
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }
                size = Some((frame.width, frame.height));
            }
            let len = frame.row_bytes() * frame.height as usize;
            // SAFETY: valid descriptor and buffer of `len` bytes.
            let n = unsafe { libc::write(fd.0, frame.data.as_ptr().cast(), len) };
            if n < 0 {
                fail(io_error(path, &std::io::Error::last_os_error()));
            } else {
                status.lock().unwrap().error = None;
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn structure_sizes_match_the_kernel() {
            assert_eq!(std::mem::size_of::<Capability>(), 104);
            assert_eq!(std::mem::size_of::<Format>(), 208);
            assert_eq!(VIDIOC_QUERYCAP, (2 << 30) | (104 << 16) | (b'V' as libc::c_ulong) << 8);
            assert_eq!(VIDIOC_S_FMT, (3 << 30) | (208 << 16) | (b'V' as libc::c_ulong) << 8 | 5);
            assert_eq!(PIX_YUYV, 0x5659_5559);
        }

        #[test]
        fn missing_device_gives_a_clear_error() {
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            let status = Mutex::new(WriterStatus::default());
            drop(tx);
            write_loop("/dev/projekt-test-absent", &rx, &status, &AtomicBool::new(false));
            let e = status.lock().unwrap().error.clone().unwrap();
            assert!(e.contains("/dev/projekt-test-absent") && e.contains("v4l2loopback"), "{e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_are_resolved_by_path_name_or_first() {
        let list = vec![
            LoopbackDevice { path: "/dev/video10".into(), name: "OBS Virtual Camera".into() },
            LoopbackDevice { path: "/dev/video11".into(), name: "Projekt".into() },
        ];
        assert_eq!(resolve("", &list).unwrap().path, "/dev/video10");
        assert_eq!(resolve("Projekt", &list).unwrap().path, "/dev/video11");
        assert_eq!(resolve(" /dev/video11 ", &list).unwrap().name, "Projekt");
        assert!(resolve("/dev/video3", &list).is_none());
        assert!(resolve("", &[]).is_none());
    }
}
