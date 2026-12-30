//! ffmpeg video decoder with hardware acceleration (`ffmpeg` feature).
//!
//! Chain: file -> packets -> decoder (hardware if possible) -> GPU frame ->
//! `av_hwframe_transfer_data` -> system frame -> swscale -> RGBA or compact NV12.
//! If the accelerator fails (context creation, `get_format`, first decode), the
//! decoder falls back to software and reports it in [`StreamInfo::notes`].

use std::ffi::{CString, c_int, c_void};
use std::path::Path;
use std::ptr;
use std::sync::Once;

use ff::ffi;
use ff::format::Pixel;
use ff::software::scaling;
use ff::util::frame::video::Video as AvFrame;
use ffmpeg_next as ff;

use crate::{MotionField, FrameFormat, HwBackend, YuvMatrix, VideoError, VideoFrame};

fn err(e: impl std::fmt::Display) -> VideoError {
    VideoError::Ffmpeg(e.to_string())
}

fn init_ffmpeg() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let _ = ff::init();
        ff::util::log::set_level(ff::util::log::Level::Error);
    });
}

/// Processing stages of a frame, to measure each cost separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeStage {
    /// Decoding only: with an accelerator the frame stays in GPU memory.
    Decode,
    /// Decoding then GPU to system memory transfer.
    Transfer,
    /// Decoding, transfer and conversion to the output format.
    Convert,
}

/// Open settings.
#[derive(Clone, Copy, Debug)]
pub struct DecoderOptions {
    pub hw: HwBackend,
    /// Format of the frames returned by [`VideoDecoder::next_frame`]. `Nv12` (with `native`) is the
    /// GPU rendering path: no colour conversion on the CPU, whatever the source format
    /// (8-bit 4:2:0 rebuilt as NV12, wide formats as [`FrameFormat::Yuv16`]). `Rgba`
    /// is reserved for explicit CPU uses (probe, tests): it is the only case where swscale converts.
    pub output: FrameFormat,
    /// Fall back to software if the accelerator fails (otherwise opening fails).
    pub allow_software_fallback: bool,
    /// With `output = Nv12`: return videos wider than 8-bit NV12 (10 bits and more,
    /// chroma 4:2:2 ou 4:4:4 : HEVC Main 10, ProRes...) telles quelles en [`FrameFormat::Yuv16`],
    /// and 8-bit 4:2:0 (YUV420P, YUVJ420P) as NV12 rebuilt by simply rearranging the
    /// chroma bytes. In both cases, without swscale: the RGB conversion is done in a
    /// shader.
    pub native: bool,
    /// Exports the motion vectors (`flags2 +export_mvs`, [`VideoFrame::motion`]).
    /// Software decoding only: the requested accelerator is then ignored.
    pub motion: bool,
}

impl Default for DecoderOptions {
    fn default() -> Self {
        DecoderOptions {
            hw: HwBackend::Auto,
            output: FrameFormat::Nv12,
            allow_software_fallback: true,
            native: true,
            motion: false,
        }
    }
}

/// Description of the opened stream.
#[derive(Clone, Debug)]
pub struct StreamInfo {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    /// Duration in seconds (0 if the container does not give it).
    pub duration: f64,
    /// Accelerator actually used (`Software` for software decoding).
    pub backend: HwBackend,
    /// Format of the frames at the decoder output (e.g. `CUDA`, `YUV420P`).
    pub decoder_format: String,
    /// Format of the frames after transfer to system memory (e.g. `NV12`).
    pub system_format: String,
    /// Display rotation announced by the container, in degrees counter-clockwise
    /// (0, 90, 180 or 270): to apply to the decoded frame.
    pub rotation: i32,
    /// Pixel aspect ratio (width / height; 1 for square pixels).
    pub sar: f64,
    /// The motion vectors are exported.
    pub motion: bool,
    /// Reasons for accelerator failures and any fallbacks.
    pub notes: Vec<String>,
}

/// ffmpeg device type and hardware pixel format for an accelerator.
fn hw_params(b: HwBackend) -> Option<(ffi::AVHWDeviceType, ffi::AVPixelFormat)> {
    match b {
        HwBackend::Cuda => Some((ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_CUDA, ffi::AVPixelFormat::AV_PIX_FMT_CUDA)),
        HwBackend::D3d11va => Some((ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_D3D11VA, ffi::AVPixelFormat::AV_PIX_FMT_D3D11)),
        HwBackend::Vaapi => Some((ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI, ffi::AVPixelFormat::AV_PIX_FMT_VAAPI)),
        HwBackend::Auto | HwBackend::Software => None,
    }
}

/// Order in which `Auto` tries accelerators, depending on the platform.
fn auto_order() -> &'static [HwBackend] {
    if cfg!(windows) {
        &[HwBackend::D3d11va, HwBackend::Cuda]
    } else {
        &[HwBackend::Cuda, HwBackend::Vaapi]
    }
}

/// `get_format` callback: accepts only the requested hardware format (stored in
/// `opaque`). Returning `NONE` makes opening fail, which triggers the software fallback.
unsafe extern "C" fn choose_format(
    ctx: *mut ffi::AVCodecContext,
    formats: *const ffi::AVPixelFormat,
) -> ffi::AVPixelFormat {
    unsafe {
        let wanted = (*ctx).opaque as isize as c_int;
        let mut p = formats;
        while *p != ffi::AVPixelFormat::AV_PIX_FMT_NONE {
            if *p as c_int == wanted {
                return *p;
            }
            p = p.add(1);
        }
        ffi::AVPixelFormat::AV_PIX_FMT_NONE
    }
}

/// Checks that the codec can work with this device (hwaccel through a hardware context).
fn codec_supported(codec: *const ffi::AVCodec, dev: ffi::AVHWDeviceType) -> bool {
    let mut i = 0;
    loop {
        let cfg = unsafe { ffi::avcodec_get_hw_config(codec, i) };
        if cfg.is_null() {
            return false;
        }
        let cfg = unsafe { &*cfg };
        // AV_CODEC_HW_CONFIG_METHOD_HW_DEVICE_CTX == 1
        if cfg.device_type == dev && (cfg.methods & 1) != 0 {
            return true;
        }
        i += 1;
    }
}

/// Creates the hardware context. For VAAPI, also tries the explicit DRM node.
fn create_device(dev: ffi::AVHWDeviceType) -> Result<*mut ffi::AVBufferRef, String> {
    let mut candidates: Vec<Option<CString>> = vec![None];
    if dev == ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI {
        candidates.push(Some(CString::new("/dev/dri/renderD128").unwrap()));
    }
    let mut last_error = 0;
    for c in candidates {
        let mut buf: *mut ffi::AVBufferRef = ptr::null_mut();
        let name = c.as_ref().map_or(ptr::null(), |s| s.as_ptr());
        let r = unsafe { ffi::av_hwdevice_ctx_create(&mut buf, dev, name, ptr::null_mut(), 0) };
        if r >= 0 {
            return Ok(buf);
        }
        last_error = r;
    }
    Err(projekt_i18n::t!("video.hw_device_failed", error = ff::Error::from(last_error)))
}

/// Decoder of a video file.
pub struct VideoDecoder {
    input: ff::format::context::Input,
    decoder: ff::decoder::Video,
    stream_index: usize,
    time_base: f64,
    /// Same as `time_base`, as an exact fraction.
    tick: (i32, i32),
    /// Start of the stream in its time base (subtracted from the timestamps).
    start_pts: i64,
    info: StreamInfo,
    output: FrameFormat,
    native: bool,
    frame: AvFrame,
    sw_frame: AvFrame,
    /// True if `frame` is a GPU frame (to be transferred).
    on_gpu: bool,
    /// True if `sw_frame` holds the transfer of `frame`.
    downloaded: bool,
    /// An already decoded frame (priming) is waiting to be consumed.
    pending: bool,
    eof_sent: bool,
    scaler: Option<(scaling::Context, (Pixel, u32, u32, Pixel))>,
    hw_device: *mut ffi::AVBufferRef,
}

// The decoder is used from a single thread at a time; the ffmpeg pointers are
// not shared.
unsafe impl Send for VideoDecoder {}

impl Drop for VideoDecoder {
    fn drop(&mut self) {
        if !self.hw_device.is_null() {
            unsafe { ffi::av_buffer_unref(&mut self.hw_device) };
        }
    }
}

impl VideoDecoder {
    /// Opens `path`, trying the requested accelerator, then software if allowed.
    pub fn open(path: impl AsRef<Path>, opts: DecoderOptions) -> Result<Self, VideoError> {
        init_ffmpeg();
        let path = path.as_ref();
        let mut notes = Vec::new();
        let mut candidates: Vec<HwBackend> = match opts.hw {
            // Motion vectors only exist with software decoding.
            _ if opts.motion => {
                if opts.hw != HwBackend::Software && opts.hw != HwBackend::Auto {
                    notes.push(projekt_i18n::t!("video.motion_needs_software", backend = opts.hw));
                }
                vec![HwBackend::Software]
            }
            HwBackend::Auto => auto_order().to_vec(),
            HwBackend::Software => vec![HwBackend::Software],
            b => vec![b],
        };
        if !opts.motion && (opts.hw == HwBackend::Auto || (opts.hw != HwBackend::Software && opts.allow_software_fallback)) {
            candidates.push(HwBackend::Software);
        }
        let n = candidates.len();
        for (i, b) in candidates.into_iter().enumerate() {
            match Self::open_with(path, b, opts) {
                Ok(mut d) => {
                    if !notes.is_empty() && !opts.motion {
                        notes.push(projekt_i18n::t!("video.software_fallback"));
                    }
                    notes.append(&mut d.info.notes);
                    d.info.notes = notes;
                    return Ok(d);
                }
                Err(e) => {
                    if i + 1 == n {
                        return Err(if notes.is_empty() { e } else { err(format!("{e} ({})", notes.join(" ; "))) });
                    }
                    notes.push(format!("{b} : {e}"));
                }
            }
        }
        Err(VideoError::NoVideoStream)
    }

    fn open_with(path: &Path, backend: HwBackend, opts: DecoderOptions) -> Result<Self, VideoError> {
        let output = opts.output;
        let input = ff::format::input(&path).map_err(err)?;
        let (stream_index, tick, fps, params, start_pts, rotation, sar) = {
            let s = input.streams().best(ff::media::Type::Video).ok_or(VideoError::NoVideoStream)?;
            let start = s.start_time();
            let start = if start == ffi::AV_NOPTS_VALUE { 0 } else { start };
            let mut fps = f64::from(s.avg_frame_rate());
            if !(fps > 0.0 && fps.is_finite()) {
                fps = f64::from(s.rate());
            }
            let sar = unsafe { (*s.as_ptr()).sample_aspect_ratio };
            let sar = if sar.num > 0 && sar.den > 0 { sar.num as f64 / sar.den as f64 } else { 1.0 };
            let rotation = s
                .side_data()
                .find(|d| d.kind() == ff::codec::packet::side_data::Type::DisplayMatrix)
                .map_or(0, |d| rotation_from_matrix(d.data()));
            (s.index(), (s.time_base().0, s.time_base().1), fps, s.parameters(), start, rotation, sar)
        };
        let duration = {
            let d = input.duration();
            if d > 0 { d as f64 / ffi::AV_TIME_BASE as f64 } else { 0.0 }
        };
        let mut ctx = ff::codec::context::Context::from_parameters(params).map_err(err)?;
        let mut hw_device: *mut ffi::AVBufferRef = ptr::null_mut();
        unsafe {
            let p = ctx.as_mut_ptr();
            match hw_params(backend) {
                Some((dev, fmt)) => {
                    let codec = ff::decoder::find(ctx.id()).ok_or_else(|| err(projekt_i18n::t!("video.codec_not_found")))?;
                    if !codec_supported(codec.as_ptr(), dev) {
                        return Err(VideoError::AcceleratorUnavailable(
                            backend,
                            projekt_i18n::t!("video.codec_unsupported_by_accelerator"),
                        ));
                    }
                    hw_device = create_device(dev).map_err(|m| VideoError::AcceleratorUnavailable(backend, m))?;
                    (*p).hw_device_ctx = ffi::av_buffer_ref(hw_device);
                    (*p).opaque = fmt as c_int as isize as *mut c_void;
                    (*p).get_format = Some(choose_format);
                }
                None => {
                    // Software: all cores (frame and slice threads).
                    (*p).thread_count = 0;
                    (*p).thread_type = 3;
                    if opts.motion {
                        (*p).flags2 |= ffi::AV_CODEC_FLAG2_EXPORT_MVS as c_int;
                    }
                }
            }
        }
        let decoder = match ctx.decoder().video() {
            Ok(d) => d,
            Err(e) => {
                if !hw_device.is_null() {
                    unsafe { ffi::av_buffer_unref(&mut hw_device) };
                }
                return Err(err(e));
            }
        };
        let info = StreamInfo {
            codec: format!("{:?}", decoder.id()).to_lowercase(),
            width: decoder.width(),
            height: decoder.height(),
            fps,
            duration,
            backend,
            decoder_format: String::new(),
            system_format: String::new(),
            rotation,
            sar,
            motion: opts.motion && backend == HwBackend::Software,
            notes: Vec::new(),
        };
        let mut d = VideoDecoder {
            input,
            decoder,
            stream_index,
            time_base: f64::from(tick.0) / f64::from(tick.1.max(1)),
            tick,
            start_pts,
            info,
            output,
            native: opts.native,
            frame: AvFrame::empty(),
            sw_frame: AvFrame::empty(),
            on_gpu: false,
            downloaded: false,
            pending: false,
            eof_sent: false,
            scaler: None,
            hw_device,
        };
        // Priming: decodes the first frame to validate the accelerator (a failure is
        // detected here rather than in the middle of playback).
        if backend != HwBackend::Software {
            if !d.advance()? {
                return Err(err(projekt_i18n::t!("video.no_frame_decoded")));
            }
            if !d.on_gpu {
                return Err(VideoError::AcceleratorUnavailable(backend, projekt_i18n::t!("video.decoder_returned_system_frames")));
            }
            d.pending = true;
        }
        Ok(d)
    }

    pub fn info(&self) -> &StreamInfo {
        &self.info
    }

    /// Decodes the next frame in the decoder without bringing it back. `false` at end of file.
    pub fn advance(&mut self) -> Result<bool, VideoError> {
        if self.pending {
            self.pending = false;
            return Ok(true);
        }
        self.downloaded = false;
        loop {
            match self.decoder.receive_frame(&mut self.frame) {
                Ok(()) => {
                    let fmt = unsafe { (*self.frame.as_ptr()).format };
                    self.on_gpu = Some(fmt) == hw_params(self.info.backend).map(|(_, f)| f as c_int);
                    if self.info.decoder_format.is_empty() {
                        self.info.decoder_format = format!("{:?}", self.frame.format());
                    }
                    return Ok(true);
                }
                Err(ff::Error::Other { errno }) if errno == ff::error::EAGAIN => {}
                Err(ff::Error::Eof) => return Ok(false),
                Err(e) => return Err(err(e)),
            }
            if self.eof_sent {
                return Ok(false);
            }
            let mut packet = ff::Packet::empty();
            match packet.read(&mut self.input) {
                Ok(()) => {
                    if packet.stream() == self.stream_index {
                        self.decoder.send_packet(&packet).map_err(err)?;
                    }
                }
                Err(ff::Error::Eof) => {
                    self.decoder.send_eof().map_err(err)?;
                    self.eof_sent = true;
                }
                Err(e) => return Err(err(e)),
            }
        }
    }

    /// Brings the current frame back to system memory (no effect if already in system memory).
    pub fn download(&mut self) -> Result<(), VideoError> {
        if !self.on_gpu || self.downloaded {
            return Ok(());
        }
        unsafe {
            ffi::av_frame_unref(self.sw_frame.as_mut_ptr());
            let r = ffi::av_hwframe_transfer_data(self.sw_frame.as_mut_ptr(), self.frame.as_ptr(), 0);
            if r < 0 {
                return Err(err(format!("av_hwframe_transfer_data : {}", ff::Error::from(r))));
            }
        }
        self.downloaded = true;
        if self.info.system_format.is_empty() {
            self.info.system_format = format!("{:?}", self.sw_frame.format());
        }
        Ok(())
    }

    /// Timestamp of the current frame in seconds, from the start of the stream.
    pub fn current_pts(&self) -> Option<f64> {
        let p = unsafe { (*self.frame.as_ptr()).best_effort_timestamp };
        (p != ffi::AV_NOPTS_VALUE).then(|| (p - self.start_pts) as f64 * self.time_base)
    }

    /// Time base of the stream: seconds per tick of its timestamps, as a fraction.
    pub fn time_base(&self) -> (i32, i32) {
        self.tick
    }

    /// Moves to the key frame preceding `seconds`: the following frames are those of the
    /// decoder from that point on (the caller discards those before the target).
    pub fn seek(&mut self, seconds: f64) -> Result<(), VideoError> {
        let container_start = unsafe { (*self.input.as_ptr()).start_time };
        let container_start = if container_start == ffi::AV_NOPTS_VALUE { 0 } else { container_start };
        let ts = (seconds.max(0.0) * ffi::AV_TIME_BASE as f64) as i64 + container_start;
        self.input.seek(ts, ..ts).map_err(err)?;
        self.decoder.flush();
        self.eof_sent = false;
        self.pending = false;
        self.downloaded = false;
        Ok(())
    }

    /// Converts the current frame to the output format (bringing it back first if needed).
    pub fn convert(&mut self) -> Result<VideoFrame, VideoError> {
        self.download()?;
        let motion = if self.info.motion { Some(Box::new(motion_field(&self.frame))) } else { None };
        let src = if self.on_gpu { &self.sw_frame } else { &self.frame };
        let (w, h, src_fmt) = (src.width(), src.height(), src.format());
        if self.info.system_format.is_empty() {
            self.info.system_format = format!("{src_fmt:?}");
        }
        let dst_fmt = match self.output {
            FrameFormat::Rgba => Pixel::RGBA,
            FrameFormat::Nv12 | FrameFormat::Yuv16 => Pixel::NV12,
        };
        let pts = self.current_pts();
        let matrix = matrix_of(src);
        // Range: the «yuvj» formats are full range by definition; otherwise the frame's
        // de l'image fait foi.
        let source_full_range = matches!(src_fmt, Pixel::YUVJ420P | Pixel::YUVJ422P | Pixel::YUVJ444P | Pixel::YUVJ440P)
            || src.color_range() == ff::color::Range::JPEG;
        // GPU rendering (`native`): no colour conversion on the CPU. Wide video (10 bits,
        // 4:2:2, 4:4:4) returned as is; 8-bit 4:2:0 rearranged as NV12; the rest goes through
        // swscale.
        if self.native && matches!(self.output, FrameFormat::Nv12 | FrameFormat::Yuv16) {
            if matches!(src_fmt, Pixel::YUV420P | Pixel::YUVJ420P) {
                let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
                return Ok(VideoFrame {
                    width: w,
                    height: h,
                    format: FrameFormat::Nv12,
                    pts_seconds: pts,
                    full_range: source_full_range,
                    data: nv12_from_yuv420(src),
                    uv_width: cw,
                    uv_height: ch,
                    unit: 256.0,
                    motion,
                    matrix,
                });
            }
            if let Some(n) = pack_native(src) {
                return Ok(VideoFrame {
                    width: w,
                    height: h,
                    format: FrameFormat::Yuv16,
                    pts_seconds: pts,
                    full_range: source_full_range,
                    data: n.data,
                    uv_width: n.cw,
                    uv_height: n.ch,
                    unit: n.unit,
                    motion,
                    matrix,
                });
            }
        }
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        if src_fmt == dst_fmt {
            return Ok(VideoFrame {
                width: w,
                height: h,
                format: self.output,
                pts_seconds: pts,
                full_range: source_full_range,
                data: pack_frame(src, self.output),
                uv_width: cw,
                uv_height: ch,
                unit: 256.0,
                motion,
                matrix,
            });
        }
        // swscale brings the «yuvj» formats back to limited range; a frame labelled
        // full range under an ordinary format keeps its values unchanged.
        let full_range = source_full_range && !matches!(src_fmt, Pixel::YUVJ420P | Pixel::YUVJ422P | Pixel::YUVJ444P | Pixel::YUVJ440P);
        let key = (src_fmt, w, h, dst_fmt);
        if self.scaler.as_ref().is_none_or(|(_, k)| *k != key) {
            let s = scaling::Context::get(src_fmt, w, h, dst_fmt, w, h, scaling::Flags::BILINEAR).map_err(err)?;
            self.scaler = Some((s, key));
        }
        let mut dst = AvFrame::new(dst_fmt, w, h);
        self.scaler.as_mut().unwrap().0.run(src, &mut dst).map_err(err)?;
        let output = if self.output == FrameFormat::Yuv16 { FrameFormat::Nv12 } else { self.output };
        Ok(VideoFrame {
            width: w,
            height: h,
            format: output,
            pts_seconds: pts,
            full_range,
            data: pack_frame(&dst, output),
            uv_width: cw,
            uv_height: ch,
            unit: 256.0,
            motion,
            matrix,
        })
    }

    /// Next complete frame (decoding, transfer, conversion). `None` at end of file.
    pub fn next_frame(&mut self) -> Result<Option<VideoFrame>, VideoError> {
        if !self.advance()? {
            return Ok(None);
        }
        self.convert().map(Some)
    }
}

/// Rebuilds NV12 (Y plane, then interleaved UV) from an 8-bit planar YUV 4:2:0 frame.
/// No colour conversion: the chroma bytes are only interleaved.
fn nv12_from_yuv420(src: &AvFrame) -> Vec<u8> {
    let (w, h) = (src.width() as usize, src.height() as usize);
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let mut out = vec![0u8; w * h + cw * 2 * ch];
    let (y_plane, uv_plane) = out.split_at_mut(w * h);
    for (r, row) in y_plane.chunks_exact_mut(w).enumerate() {
        row.copy_from_slice(&src.data(0)[r * src.stride(0)..][..w]);
    }
    for (r, row) in uv_plane.chunks_exact_mut(cw * 2).enumerate() {
        let u_row = &src.data(1)[r * src.stride(1)..][..cw];
        let v_row = &src.data(2)[r * src.stride(2)..][..cw];
        for ((d, u), v) in row.as_chunks_mut::<2>().0.iter_mut().zip(u_row).zip(v_row) {
            d[0] = *u;
            d[1] = *v;
        }
    }
    out
}

/// Copies the planes of an ffmpeg frame into a buffer without row padding.
fn pack_frame(f: &AvFrame, format: FrameFormat) -> Vec<u8> {
    let (w, h) = (f.width() as usize, f.height() as usize);
    let mut out = Vec::with_capacity(format.byte_size(w as u32, h as u32));
    let mut plane = |idx: usize, row_bytes: usize, rows: usize| {
        let (data, stride) = (f.data(idx), f.stride(idx));
        for y in 0..rows {
            out.extend_from_slice(&data[y * stride..y * stride + row_bytes]);
        }
    };
    match format {
        FrameFormat::Rgba => plane(0, w * 4, h),
        FrameFormat::Nv12 => {
            plane(0, w, h);
            plane(1, w.div_ceil(2) * 2, h.div_ceil(2));
        }
        FrameFormat::Yuv16 => unreachable!("the Yuv16 format goes through pack_native"),
    }
    out
}

/// YUV matrix announced by the frame (BT.709 by default, as before).
fn matrix_of(f: &AvFrame) -> YuvMatrix {
    use ff::color::Space;
    match f.color_space() {
        Space::BT470BG | Space::SMPTE170M | Space::FCC | Space::SMPTE240M => YuvMatrix::Bt601,
        Space::BT2020NCL | Space::BT2020CL => YuvMatrix::Bt2020,
        _ => YuvMatrix::Bt709,
    }
}

/// Display rotation (degrees, counter-clockwise, 0/90/180/270) from an ffmpeg display
/// matrix (9 32-bit integers). 0 if the data is invalid.
fn rotation_from_matrix(bytes: &[u8]) -> i32 {
    if bytes.len() < 36 {
        return 0;
    }
    let mut m = [0i32; 9];
    for (i, c) in bytes.as_chunks::<4>().0.iter().take(9).enumerate() {
        m[i] = i32::from_ne_bytes([c[0], c[1], c[2], c[3]]);
    }
    let angle = unsafe { ffi::av_display_rotation_get(m.as_ptr()) };
    if !angle.is_finite() {
        return 0;
    }
    (((angle / 90.0).round() as i32).rem_euclid(4)) * 90
}

/// Motion field of the decoded frame (zero if the decoder did not export any: intra
/// frame, or format without vectors).
fn motion_field(f: &AvFrame) -> MotionField {
    let mut field = MotionField::zero(f.width(), f.height());
    unsafe {
        let sd = ffi::av_frame_get_side_data(f.as_ptr(), ffi::AVFrameSideDataType::AV_FRAME_DATA_MOTION_VECTORS);
        if sd.is_null() || (*sd).data.is_null() {
            return field;
        }
        let n = (*sd).size / std::mem::size_of::<ffi::AVMotionVector>();
        let vectors = std::slice::from_raw_parts((*sd).data as *const ffi::AVMotionVector, n);
        for v in vectors {
            let scale = if v.motion_scale > 0 { v.motion_scale as f32 } else { 1.0 };
            // `src = dst + motion / scale`: the content therefore moved by `-motion` from a
            // past reference, by `+motion` from a future reference.
            let sign = if v.source > 0 { 1.0 } else { -1.0 };
            let (dx, dy) = (sign * v.motion_x as f32 / scale, sign * v.motion_y as f32 / scale);
            // The `dst` position designates the centre of the block.
            let (bw, bh) = (v.w as i32, v.h as i32);
            field.fill(v.dst_x as i32 - bw / 2, v.dst_y as i32 - bh / 2, bw, bh, dx, dy);
        }
    }
    field
}

/// «Wide» frame packed as `Yuv16`: Y plane then interleaved UV plane, 16-bit little-endian.
struct PackedNative {
    data: Vec<u8>,
    cw: u32,
    ch: u32,
    unit: f32,
}

/// Packs planar YUV formats of more than 8 bits, or with chroma other than 4:2:0, as well
/// as P010 / P016 (hardware). `None` for everything else (NV12, RGB...), which follows the
/// swscale vers NV12.
fn pack_native(src: &AvFrame) -> Option<PackedNative> {
    let fmt = src.format();
    let (w, h) = (src.width() as usize, src.height() as usize);
    if matches!(fmt, Pixel::P010LE | Pixel::P016LE) {
        // Y (16 bits) then interleaved UV (16 bits): already in the wanted layout.
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        let mut data = Vec::with_capacity(w * h * 2 + cw * ch * 4);
        for y in 0..h {
            data.extend_from_slice(&src.data(0)[y * src.stride(0)..][..w * 2]);
        }
        for y in 0..ch {
            data.extend_from_slice(&src.data(1)[y * src.stride(1)..][..cw * 4]);
        }
        // Left-aligned values: 1.0 corresponds to 65536.
        return Some(PackedNative { data, cw: cw as u32, ch: ch as u32, unit: 65536.0 });
    }
    let desc = unsafe { ffi::av_pix_fmt_desc_get(ffi::AVPixelFormat::from(fmt)).as_ref()? };
    let forbidden = (ffi::AV_PIX_FMT_FLAG_BE | ffi::AV_PIX_FMT_FLAG_PAL | ffi::AV_PIX_FMT_FLAG_RGB) as u64;
    if desc.flags & forbidden != 0
        || desc.flags & ffi::AV_PIX_FMT_FLAG_PLANAR as u64 == 0
        || desc.nb_components < 3
        || desc.comp[0].plane != 0
        || desc.comp[1].plane != 1
        || desc.comp[2].plane != 2
        || !cfg!(target_endian = "little")
    {
        return None;
    }
    let depth = desc.comp[0].depth;
    if !(8..=16).contains(&depth) {
        return None;
    }
    let (sx, sy) = (desc.log2_chroma_w as usize, desc.log2_chroma_h as usize);
    if depth == 8 && sx == 1 && sy == 1 {
        return None; // 8-bit 4:2:0: rearranged as NV12 (`nv12_from_yuv420`)
    }
    let wide = depth > 8;
    let (cw, ch) = (w.div_ceil(1 << sx), h.div_ceil(1 << sy));
    let mut data = Vec::with_capacity(w * h * 2 + cw * ch * 4);
    let (y, u, v) = (src.data(0), src.data(1), src.data(2));
    let (sy_, su, sv) = (src.stride(0), src.stride(1), src.stride(2));
    for r in 0..h {
        let row = &y[r * sy_..];
        if wide {
            data.extend_from_slice(&row[..w * 2]);
        } else {
            data.extend(row[..w].iter().flat_map(|&p| [p, 0]));
        }
    }
    for r in 0..ch {
        let (u_row, v_row) = (&u[r * su..], &v[r * sv..]);
        if wide {
            for x in 0..cw {
                data.extend_from_slice(&u_row[x * 2..x * 2 + 2]);
                data.extend_from_slice(&v_row[x * 2..x * 2 + 2]);
            }
        } else {
            for x in 0..cw {
                data.extend_from_slice(&[u_row[x], 0, v_row[x], 0]);
            }
        }
    }
    Some(PackedNative { data, cw: cw as u32, ch: ch as u32, unit: (1u32 << depth) as f32 })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 8-bit YUV 4:2:0 frame in 4K (3840x2160) with distinct values per plane.
    fn yuv420_4k() -> AvFrame {
        let (w, h) = (3840usize, 2160usize);
        let mut src = AvFrame::new(Pixel::YUV420P, w as u32, h as u32);
        for p in 0..3 {
            let (lw, lh) = if p == 0 { (w, h) } else { (w / 2, h / 2) };
            let stride = src.stride(p);
            let plane = src.data_mut(p);
            for y in 0..lh {
                for x in 0..lw {
                    plane[y * stride + x] = ((x * 7 + y * 3 + p * 50) % 256) as u8;
                }
            }
        }
        src
    }

    #[test]
    fn yuv420_8_bit_4k_rebuilds_as_nv12_without_changing_values() {
        let src = yuv420_4k();
        let (w, h) = (src.width() as usize, src.height() as usize);
        let nv = nv12_from_yuv420(&src);
        assert_eq!(nv.len(), FrameFormat::Nv12.byte_size(w as u32, h as u32));
        for y in 0..h {
            assert_eq!(&nv[y * w..(y + 1) * w], &src.data(0)[y * src.stride(0)..][..w], "Y plane, row {y}");
        }
        let uv = &nv[w * h..];
        for y in 0..h / 2 {
            for x in 0..w / 2 {
                let i = y * w + 2 * x;
                assert_eq!(uv[i], src.data(1)[y * src.stride(1) + x], "U {x},{y}");
                assert_eq!(uv[i + 1], src.data(2)[y * src.stride(2) + x], "V {x},{y}");
            }
        }
    }
}
