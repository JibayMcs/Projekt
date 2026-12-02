//! V4L2 backend (Linux): webcams and UVC HDMI capture cards, single-planar capture with
//! memory-mapped buffers.
//!
//! The few structures and ioctls needed are declared here by hand (layout of
//! `linux/videodev2.h` on 64-bit targets, checked by the size assertions below): no bindgen,
//! hence no libclang at build time.

use std::ffi::CString;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

use super::{CameraFrame, DeviceInfo, FormatOption, Mode, PixelFormat, Stream, fourcc, pack_frame, order_rates};
use crate::YuvMatrix;

const BUF_TYPE_VIDEO_CAPTURE: u32 = 1;
const MEMORY_MMAP: u32 = 1;
const CAP_VIDEO_CAPTURE: u32 = 0x0000_0001;
const CAP_STREAMING: u32 = 0x0400_0000;
const CAP_DEVICE_CAPS: u32 = 0x8000_0000;
const FRMSIZE_TYPE_DISCRETE: u32 = 1;
const FRMIVAL_TYPE_DISCRETE: u32 = 1;
const BUF_FLAG_ERROR: u32 = 0x0000_0040;
const CAP_TIMEPERFRAME: u32 = 0x1000;
const YCBCR_ENC_601: u32 = 1;
const YCBCR_ENC_709: u32 = 2;
const QUANTIZATION_FULL_RANGE: u32 = 1;
const QUANTIZATION_LIM_RANGE: u32 = 2;
/// Buffers queued to the driver.
const BUFFER_COUNT: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy)]
struct Capability {
    driver: [u8; 16],
    card: [u8; 32],
    bus_info: [u8; 32],
    version: u32,
    capabilities: u32,
    device_caps: u32,
    reserved: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct FmtDesc {
    index: u32,
    type_: u32,
    flags: u32,
    description: [u8; 32],
    pixelformat: u32,
    mbus_code: u32,
    reserved: [u32; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct FrmSizeEnum {
    index: u32,
    pixel_format: u32,
    type_: u32,
    /// Discrete: (width, height); stepwise: min_width, max_width, step_width, min_height,
    /// max_height, step_height.
    size: [u32; 6],
    reserved: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct FrmIvalEnum {
    index: u32,
    pixel_format: u32,
    width: u32,
    height: u32,
    type_: u32,
    /// Discrete: (numerator, denominator); stepwise: min, max, step fractions.
    interval: [u32; 6],
    reserved: [u32; 2],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PixFormat {
    width: u32,
    height: u32,
    pixelformat: u32,
    field: u32,
    bytesperline: u32,
    sizeimage: u32,
    colorspace: u32,
    priv_: u32,
    flags: u32,
    ycbcr_enc: u32,
    quantization: u32,
    xfer_func: u32,
}

/// `struct v4l2_format`: the union is 8-byte aligned (it holds pointers), hence `_align`.
#[repr(C)]
#[derive(Clone, Copy)]
struct Format {
    type_: u32,
    _align: u32,
    pix: PixFormat,
    raw: [u8; 200 - 48],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CaptureParm {
    capability: u32,
    capturemode: u32,
    timeperframe: [u32; 2],
    extendedmode: u32,
    readbuffers: u32,
    reserved: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct StreamParm {
    type_: u32,
    capture: CaptureParm,
    raw: [u8; 200 - 40],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RequestBuffers {
    count: u32,
    type_: u32,
    memory: u32,
    capabilities: u32,
    flags: u8,
    reserved: [u8; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Buffer {
    index: u32,
    type_: u32,
    bytesused: u32,
    flags: u32,
    field: u32,
    timestamp: libc::timeval,
    timecode: [u32; 4],
    sequence: u32,
    memory: u32,
    /// `m.offset` for memory-mapped buffers (the union is pointer sized).
    offset: u64,
    length: u32,
    reserved2: u32,
    request_fd: u32,
}

#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<Capability>() == 104);
    assert!(size_of::<FmtDesc>() == 64);
    assert!(size_of::<FrmSizeEnum>() == 44);
    assert!(size_of::<FrmIvalEnum>() == 52);
    assert!(size_of::<Format>() == 208);
    assert!(size_of::<StreamParm>() == 204);
    assert!(size_of::<RequestBuffers>() == 20);
    assert!(size_of::<Buffer>() == 88);
};

const fn ioc(dir: u64, nr: u64, size: usize) -> u64 {
    (dir << 30) | ((size as u64) << 16) | ((b'V' as u64) << 8) | nr
}
const READ: u64 = 2;
const WRITE: u64 = 1;
const QUERYCAP: u64 = ioc(READ, 0, size_of::<Capability>());
const ENUM_FMT: u64 = ioc(READ | WRITE, 2, size_of::<FmtDesc>());
const S_FMT: u64 = ioc(READ | WRITE, 5, size_of::<Format>());
const REQBUFS: u64 = ioc(READ | WRITE, 8, size_of::<RequestBuffers>());
const QUERYBUF: u64 = ioc(READ | WRITE, 9, size_of::<Buffer>());
const QBUF: u64 = ioc(READ | WRITE, 15, size_of::<Buffer>());
const DQBUF: u64 = ioc(READ | WRITE, 17, size_of::<Buffer>());
const STREAMON: u64 = ioc(WRITE, 18, size_of::<i32>());
const STREAMOFF: u64 = ioc(WRITE, 19, size_of::<i32>());
const G_PARM: u64 = ioc(READ | WRITE, 21, size_of::<StreamParm>());
const S_PARM: u64 = ioc(READ | WRITE, 22, size_of::<StreamParm>());
const ENUM_FRAMESIZES: u64 = ioc(READ | WRITE, 74, size_of::<FrmSizeEnum>());
const ENUM_FRAMEINTERVALS: u64 = ioc(READ | WRITE, 75, size_of::<FrmIvalEnum>());

/// A zeroed structure (all of them are plain integers).
fn zeroed<T: Copy>() -> T {
    // SAFETY: only used for the `repr(C)` integer structures above, valid when zeroed.
    unsafe { std::mem::zeroed() }
}

/// `ioctl` retried on EINTR.
fn xioctl<T>(fd: &OwnedFd, request: u64, arg: &mut T) -> io::Result<()> {
    loop {
        // SAFETY: `arg` is the structure the request expects (sizes encoded in `request`).
        let r = unsafe { libc::ioctl(fd.as_raw_fd(), request as _, arg as *mut T) };
        if r != -1 {
            return Ok(());
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
}

fn open_fd(path: &str) -> io::Result<OwnedFd> {
    let c = CString::new(path).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    // SAFETY: plain open of a path; the descriptor is owned right away.
    let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDWR | libc::O_NONBLOCK | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `fd` is a fresh descriptor that nothing else owns.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

fn text(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}

/// Capture devices `/dev/videoN` (metadata nodes and other non-capture nodes skipped), in
/// number order.
pub(super) fn devices(with_formats: bool) -> Vec<DeviceInfo> {
    let mut paths: Vec<(u32, String)> = std::fs::read_dir("/dev")
        .map(|it| {
            it.filter_map(|e| e.ok())
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().into_owned();
                    let n: u32 = name.strip_prefix("video")?.parse().ok()?;
                    Some((n, format!("/dev/{name}")))
                })
                .collect()
        })
        .unwrap_or_default();
    paths.sort();
    let mut list = Vec::new();
    for (_, path) in paths {
        let Ok(fd) = open_fd(&path) else { continue };
        let mut cap: Capability = zeroed();
        if xioctl(&fd, QUERYCAP, &mut cap).is_err() {
            continue;
        }
        let caps = if cap.capabilities & CAP_DEVICE_CAPS != 0 { cap.device_caps } else { cap.capabilities };
        if caps & CAP_VIDEO_CAPTURE == 0 || caps & CAP_STREAMING == 0 {
            continue;
        }
        let name = text(&cap.card);
        let formats = if with_formats { formats_of(&fd) } else { Vec::new() };
        list.push(DeviceInfo { name: if name.is_empty() { path.clone() } else { name }, id: path, formats });
    }
    list
}

pub(super) fn formats(path: &str) -> Vec<FormatOption> {
    open_fd(path).map(|fd| formats_of(&fd)).unwrap_or_default()
}

/// Usual sizes offered for a device that announces a range of sizes.
const COMMON_SIZES: [(u32, u32); 6] = [(640, 480), (1280, 720), (1920, 1080), (2560, 1440), (3840, 2160), (4096, 2160)];

fn formats_of(fd: &OwnedFd) -> Vec<FormatOption> {
    let mut out = Vec::new();
    for index in 0..64 {
        let mut d: FmtDesc = zeroed();
        d.index = index;
        d.type_ = BUF_TYPE_VIDEO_CAPTURE;
        if xioctl(fd, ENUM_FMT, &mut d).is_err() {
            break;
        }
        let Some(format) = PixelFormat::from_fourcc(d.pixelformat) else { continue };
        for (width, height) in sizes(fd, d.pixelformat) {
            out.push(FormatOption { format, width, height, rates: rates(fd, d.pixelformat, width, height) });
        }
    }
    out
}

fn sizes(fd: &OwnedFd, pixelformat: u32) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    for index in 0..256 {
        let mut s: FrmSizeEnum = zeroed();
        s.index = index;
        s.pixel_format = pixelformat;
        if xioctl(fd, ENUM_FRAMESIZES, &mut s).is_err() {
            break;
        }
        if s.type_ == FRMSIZE_TYPE_DISCRETE {
            out.push((s.size[0], s.size[1]));
        } else {
            // Stepwise or continuous: the usual sizes in the range, and the largest.
            let [min_w, max_w, _, min_h, max_h, _] = s.size;
            for (w, h) in COMMON_SIZES {
                if (min_w..=max_w).contains(&w) && (min_h..=max_h).contains(&h) {
                    out.push((w, h));
                }
            }
            if !out.contains(&(max_w, max_h)) {
                out.push((max_w, max_h));
            }
            break;
        }
    }
    out
}

fn rates(fd: &OwnedFd, pixelformat: u32, width: u32, height: u32) -> Vec<f32> {
    let mut out = Vec::new();
    let fps = |num: u32, den: u32| if num == 0 { 0.0 } else { den as f32 / num as f32 };
    for index in 0..64 {
        let mut i: FrmIvalEnum = zeroed();
        i.index = index;
        i.pixel_format = pixelformat;
        i.width = width;
        i.height = height;
        if xioctl(fd, ENUM_FRAMEINTERVALS, &mut i).is_err() {
            break;
        }
        if i.type_ == FRMIVAL_TYPE_DISCRETE {
            out.push(fps(i.interval[0], i.interval[1]));
        } else {
            // Range of intervals: its fastest and slowest rates, and the usual ones in between.
            let (fast, slow) = (fps(i.interval[0], i.interval[1]), fps(i.interval[2], i.interval[3]));
            out.push(fast);
            out.push(slow);
            out.extend([60.0, 50.0, 30.0, 25.0, 15.0].into_iter().filter(|r| *r <= fast && *r >= slow));
            break;
        }
    }
    order_rates(&mut out);
    out
}

struct Mapping {
    ptr: *mut libc::c_void,
    length: usize,
}

/// An open V4L2 stream.
pub(super) struct V4l2Stream {
    fd: OwnedFd,
    maps: Vec<Mapping>,
    mode: Mode,
    stride: usize,
    matrix: Option<YuvMatrix>,
    full_range: Option<bool>,
    streaming: bool,
}

fn error(path: &str, step: &str, e: io::Error) -> String {
    match e.raw_os_error() {
        Some(libc::EBUSY) => projekt_i18n::t!("camera.error.busy", device = path),
        Some(libc::EACCES) | Some(libc::EPERM) => projekt_i18n::t!("camera.error.permission", device = path),
        _ => projekt_i18n::t!("camera.error.v4l2", device = path, step = step, e = e),
    }
}

pub(super) fn open(path: &str, mode: Mode) -> Result<V4l2Stream, String> {
    let fd = open_fd(path).map_err(|e| error(path, "open", e))?;
    let code = match mode.format {
        PixelFormat::Yuyv => fourcc(b"YUYV"),
        PixelFormat::Nv12 => fourcc(b"NV12"),
        PixelFormat::Mjpeg => fourcc(b"MJPG"),
    };
    let mut f: Format = zeroed();
    f.type_ = BUF_TYPE_VIDEO_CAPTURE;
    f.pix.width = mode.width;
    f.pix.height = mode.height;
    f.pix.pixelformat = code;
    let set = xioctl(&fd, S_FMT, &mut f);
    if set.is_err() && mode.format == PixelFormat::Mjpeg {
        // Some drivers name MJPEG `JPEG`.
        f.pix.pixelformat = fourcc(b"JPEG");
        xioctl(&fd, S_FMT, &mut f).map_err(|e| error(path, "VIDIOC_S_FMT", e))?;
    } else {
        set.map_err(|e| error(path, "VIDIOC_S_FMT", e))?;
    }
    if PixelFormat::from_fourcc(f.pix.pixelformat) != Some(mode.format) {
        return Err(projekt_i18n::t!("camera.error.format_refused", device = path, format = mode.format.name()));
    }
    let mut applied = Mode { format: mode.format, width: f.pix.width, height: f.pix.height, fps: mode.fps };
    if mode.fps > 0.0 {
        let mut p: StreamParm = zeroed();
        p.type_ = BUF_TYPE_VIDEO_CAPTURE;
        if xioctl(&fd, G_PARM, &mut p).is_ok() && p.capture.capability & CAP_TIMEPERFRAME != 0 {
            p.capture.timeperframe = [1000, (mode.fps * 1000.0).round() as u32];
            if xioctl(&fd, S_PARM, &mut p).is_ok() && p.capture.timeperframe[0] != 0 {
                applied.fps = p.capture.timeperframe[1] as f32 / p.capture.timeperframe[0] as f32;
            }
        }
    }
    let mut req: RequestBuffers = zeroed();
    req.count = BUFFER_COUNT;
    req.type_ = BUF_TYPE_VIDEO_CAPTURE;
    req.memory = MEMORY_MMAP;
    xioctl(&fd, REQBUFS, &mut req).map_err(|e| error(path, "VIDIOC_REQBUFS", e))?;
    if req.count == 0 {
        return Err(projekt_i18n::t!("camera.error.v4l2", device = path, step = "VIDIOC_REQBUFS", e = "0 buffer"));
    }
    let mut stream = V4l2Stream {
        fd,
        maps: Vec::new(),
        mode: applied,
        stride: f.pix.bytesperline as usize,
        matrix: match f.pix.ycbcr_enc {
            YCBCR_ENC_601 => Some(YuvMatrix::Bt601),
            YCBCR_ENC_709 => Some(YuvMatrix::Bt709),
            _ => None,
        },
        full_range: match f.pix.quantization {
            QUANTIZATION_FULL_RANGE => Some(true),
            QUANTIZATION_LIM_RANGE => Some(false),
            _ => None,
        },
        streaming: false,
    };
    for index in 0..req.count {
        let mut b: Buffer = zeroed();
        b.index = index;
        b.type_ = BUF_TYPE_VIDEO_CAPTURE;
        b.memory = MEMORY_MMAP;
        xioctl(&stream.fd, QUERYBUF, &mut b).map_err(|e| error(path, "VIDIOC_QUERYBUF", e))?;
        // SAFETY: maps the driver buffer described by QUERYBUF; unmapped in `drop`.
        let ptr = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                b.length as usize,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                stream.fd.as_raw_fd(),
                b.offset as libc::off_t,
            )
        };
        if ptr == libc::MAP_FAILED {
            return Err(error(path, "mmap", io::Error::last_os_error()));
        }
        stream.maps.push(Mapping { ptr, length: b.length as usize });
        xioctl(&stream.fd, QBUF, &mut b).map_err(|e| error(path, "VIDIOC_QBUF", e))?;
    }
    let mut kind = BUF_TYPE_VIDEO_CAPTURE as i32;
    xioctl(&stream.fd, STREAMON, &mut kind).map_err(|e| error(path, "VIDIOC_STREAMON", e))?;
    stream.streaming = true;
    Ok(stream)
}

impl Stream for V4l2Stream {
    fn mode(&self) -> Mode {
        self.mode
    }

    fn next_frame(&mut self) -> Result<Option<CameraFrame>, String> {
        let mut p = libc::pollfd { fd: self.fd.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: one valid pollfd.
        let r = unsafe { libc::poll(&mut p, 1, 200) };
        if r < 0 {
            let e = io::Error::last_os_error();
            return if e.kind() == io::ErrorKind::Interrupted { Ok(None) } else { Err(e.to_string()) };
        }
        if r == 0 {
            return Ok(None);
        }
        if p.revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0 && p.revents & libc::POLLIN == 0 {
            return Err(projekt_i18n::t!("camera.error.unplugged"));
        }
        let mut b: Buffer = zeroed();
        b.type_ = BUF_TYPE_VIDEO_CAPTURE;
        b.memory = MEMORY_MMAP;
        if let Err(e) = xioctl(&self.fd, DQBUF, &mut b) {
            return match e.raw_os_error() {
                Some(libc::EAGAIN) => Ok(None),
                Some(libc::ENODEV) | Some(libc::ENXIO) => Err(projekt_i18n::t!("camera.error.unplugged")),
                _ => Err(e.to_string()),
            };
        }
        let frame = match self.maps.get(b.index as usize) {
            Some(m) if b.flags & BUF_FLAG_ERROR == 0 => {
                let used = (b.bytesused as usize).min(m.length);
                // SAFETY: the buffer is dequeued: the driver does not write it until QBUF.
                let bytes = unsafe { std::slice::from_raw_parts(m.ptr as *const u8, used) };
                let stride = (self.mode.format != PixelFormat::Mjpeg && self.stride > 0).then_some(self.stride);
                // A corrupt frame (truncated JPEG) is skipped, not fatal.
                pack_frame(self.mode.format, self.mode.width, self.mode.height, stride, bytes).ok()
            }
            _ => None,
        };
        xioctl(&self.fd, QBUF, &mut b).map_err(|e| e.to_string())?;
        Ok(frame.map(|mut f| {
            if f.layout != super::FrameLayout::Rgba {
                f.matrix = self.matrix;
                f.full_range = self.full_range;
            }
            f
        }))
    }
}

impl Drop for V4l2Stream {
    fn drop(&mut self) {
        if self.streaming {
            let mut kind = BUF_TYPE_VIDEO_CAPTURE as i32;
            let _ = xioctl(&self.fd, STREAMOFF, &mut kind);
        }
        for m in &self.maps {
            // SAFETY: mapping made in `open`, unmapped once.
            unsafe { libc::munmap(m.ptr, m.length) };
        }
    }
}
