//! ffmpeg video file writer (`ffmpeg` feature): RGBA8 frames -> swscale (BT.709, limited
//! range) -> encoder -> container, with an optional stereo audio track (AAC, or Opus in WebM).
//!
//! The encoders of the requested codec ([`crate::export::candidates`]) are tried in order: the
//! first one that opens wins. NVENC, QSV and AMF take frames from system memory (NV12); VAAPI
//! takes GPU surfaces, so the frames are uploaded with `av_hwframe_transfer_data`.

use std::ptr;
use std::sync::Once;

use ff::ffi;
use ff::format::{Pixel, Sample, sample};
use ff::software::scaling;
use ff::util::frame::audio::Audio as AvAudio;
use ff::util::frame::video::Video as AvFrame;
use ff::{ChannelLayout, Dictionary, Packet, Rational, codec, encoder};
use ffmpeg_next as ff;

use crate::VideoError;
use crate::export::{AUDIO_RATE, Codec, EncodeSettings, Sink, candidates};

fn err(e: impl std::fmt::Display) -> VideoError {
    VideoError::Ffmpeg(e.to_string())
}

fn init() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let _ = ff::init();
        ff::util::log::set_level(ff::util::log::Level::Fatal);
    });
}

/// Outcome of `receive_packet`: true with a packet, false when the encoder has none ready (or is
/// flushed), else its error.
fn received(result: Result<(), ff::Error>) -> Result<bool, VideoError> {
    match result {
        Ok(()) => Ok(true),
        Err(ff::Error::Eof) => Ok(false),
        Err(ff::Error::Other { errno }) if errno == ff::error::EAGAIN => Ok(false),
        Err(e) => Err(err(e)),
    }
}

/// VAAPI device and frame pool of a VAAPI encoder.
struct HwFrames {
    device: *mut ffi::AVBufferRef,
    frames: *mut ffi::AVBufferRef,
}

impl Drop for HwFrames {
    fn drop(&mut self) {
        unsafe {
            ffi::av_buffer_unref(&mut self.frames);
            ffi::av_buffer_unref(&mut self.device);
        }
    }
}

fn vaapi_frames(width: u32, height: u32) -> Result<HwFrames, VideoError> {
    unsafe {
        let mut device = ptr::null_mut();
        let r = ffi::av_hwdevice_ctx_create(
            &mut device,
            ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI,
            ptr::null(),
            ptr::null_mut(),
            0,
        );
        if r < 0 {
            return Err(err(ff::Error::from(r)));
        }
        let mut frames = ffi::av_hwframe_ctx_alloc(device);
        if frames.is_null() {
            ffi::av_buffer_unref(&mut device);
            return Err(err("av_hwframe_ctx_alloc"));
        }
        let ctx = (*frames).data as *mut ffi::AVHWFramesContext;
        (*ctx).format = ffi::AVPixelFormat::AV_PIX_FMT_VAAPI;
        (*ctx).sw_format = ffi::AVPixelFormat::AV_PIX_FMT_NV12;
        (*ctx).width = width as i32;
        (*ctx).height = height as i32;
        (*ctx).initial_pool_size = 16;
        let r = ffi::av_hwframe_ctx_init(frames);
        if r < 0 {
            ffi::av_buffer_unref(&mut frames);
            ffi::av_buffer_unref(&mut device);
            return Err(err(ff::Error::from(r)));
        }
        Ok(HwFrames { device, frames })
    }
}

/// Options of an encoder: a speed suited to live recording, no skipped frames.
fn options(name: &str) -> Dictionary<'static> {
    let mut d = Dictionary::new();
    let pairs: &[(&str, &str)] = match name {
        n if n.ends_with("_nvenc") => &[("preset", "p4")],
        n if n.ends_with("_qsv") => &[("preset", "medium")],
        n if n.ends_with("_amf") => &[("quality", "balanced")],
        "libx264" | "libx265" => &[("preset", "veryfast")],
        "libsvtav1" => &[("preset", "10")],
        "libaom-av1" => &[("cpu-used", "8"), ("row-mt", "1")],
        "librav1e" => &[("speed", "10")],
        "libvpx-vp9" => &[("deadline", "realtime"), ("cpu-used", "8"), ("row-mt", "1")],
        "libopenh264" => &[("allow_skip_frames", "0")],
        "prores_ks" => &[("profile", "2")],
        _ => &[],
    };
    for (k, v) in pairs {
        d.set(k, v);
    }
    d
}

/// Pixel format given to the encoder: NV12 for the hardware ones, else 4:2:0, else the
/// ProRes 4:2:2 10-bit, else its first one.
fn pixel_format(c: &codec::codec::Codec, name: &str) -> Pixel {
    if name.ends_with("_vaapi") {
        return Pixel::VAAPI;
    }
    let formats: Vec<Pixel> = c.video().ok().and_then(|v| v.formats()).map(|f| f.collect()).unwrap_or_default();
    let hardware = crate::export::is_hardware(name);
    let preferred: &[Pixel] =
        if hardware { &[Pixel::NV12, Pixel::YUV420P] } else { &[Pixel::YUV420P, Pixel::NV12, Pixel::YUV422P10LE, Pixel::YUV422P] };
    preferred.iter().copied().find(|p| formats.contains(p)).or_else(|| formats.first().copied()).unwrap_or(Pixel::YUV420P)
}

struct VideoStream {
    encoder: encoder::Video,
    index: usize,
    time_base: Rational,
    /// Time base of the encoder: one tick per frame.
    tick: Rational,
    name: String,
    hw: Option<HwFrames>,
    scaler: scaling::Context,
    rgba: AvFrame,
    converted: AvFrame,
}

struct AudioStream {
    encoder: encoder::Audio,
    index: usize,
    time_base: Rational,
    format: Sample,
    frame_size: usize,
    /// Interleaved stereo samples not encoded yet.
    pending: Vec<f32>,
    pts: i64,
}

/// A video file being written (see the module documentation).
pub struct VideoEncoder {
    output: ff::format::context::Output,
    video: VideoStream,
    audio: Option<AudioStream>,
    finished: bool,
}

// The ffmpeg contexts are only used by the thread that owns the writer.
unsafe impl Send for VideoEncoder {}

/// Opens the first encoder of `names` that accepts the settings.
fn open_video(
    names: &[&str],
    settings: &EncodeSettings,
    global_header: bool,
) -> Result<(encoder::Video, codec::codec::Codec, String, Option<HwFrames>), VideoError> {
    let mut reasons = Vec::new();
    for &name in names {
        let Some(c) = encoder::find_by_name(name) else { continue };
        // Kvazaar only encodes sizes that are multiples of 8 (it fails with a bare ENOSYS).
        if name == "libkvazaar" && (!settings.width.is_multiple_of(8) || !settings.height.is_multiple_of(8)) {
            let reason = projekt_i18n::t!("export.error.multiple_of_8", width = settings.width, height = settings.height);
            reasons.push(format!("{name}: {reason}"));
            continue;
        }
        let attempt = (|| -> Result<_, VideoError> {
            let mut e = codec::context::Context::new_with_codec(c).encoder().video().map_err(err)?;
            e.set_width(settings.width);
            e.set_height(settings.height);
            let format = pixel_format(&c, name);
            e.set_format(format);
            let fps = settings.fps.max(1) as i32;
            e.set_time_base(Rational(1, fps));
            e.set_frame_rate(Some(Rational(fps, 1)));
            e.set_gop(settings.fps.max(1) * 2);
            e.set_max_b_frames(0);
            e.set_bit_rate(settings.bitrate());
            e.set_colorspace(ff::color::Space::BT709);
            e.set_color_range(ff::color::Range::MPEG);
            e.set_color_primaries(ff::color::Primaries::BT709);
            e.set_color_transfer_characteristic(ff::color::TransferCharacteristic::BT709);
            if global_header {
                e.set_flags(codec::Flags::GLOBAL_HEADER);
            }
            let hw = if format == Pixel::VAAPI {
                let hw = vaapi_frames(settings.width, settings.height)?;
                unsafe { (*e.as_mut_ptr()).hw_frames_ctx = ffi::av_buffer_ref(hw.frames) };
                Some(hw)
            } else {
                None
            };
            let opened = e.open_with(options(name)).map_err(err)?;
            Ok((opened, hw))
        })();
        match attempt {
            Ok((e, hw)) => return Ok((e, c, name.to_string(), hw)),
            Err(e) => reasons.push(format!("{name}: {e}")),
        }
    }
    Err(VideoError::Ffmpeg(projekt_i18n::t!("export.error.no_encoder", tried = reasons.join(" ; "))))
}

fn open_audio(webm: bool, global_header: bool) -> Result<(encoder::Audio, codec::codec::Codec, Sample), VideoError> {
    let names: &[&str] = if webm { &["libopus", "opus", "libvorbis"] } else { &["aac"] };
    let mut reasons = Vec::new();
    for &name in names {
        let Some(c) = encoder::find_by_name(name) else { continue };
        let formats: Vec<Sample> = c.audio().ok().and_then(|a| a.formats()).map(|f| f.collect()).unwrap_or_default();
        let preferred = [
            Sample::F32(sample::Type::Planar),
            Sample::F32(sample::Type::Packed),
            Sample::I16(sample::Type::Packed),
            Sample::I16(sample::Type::Planar),
        ];
        let Some(format) = preferred.iter().copied().find(|f| formats.is_empty() || formats.contains(f)) else { continue };
        let attempt = (|| -> Result<encoder::Audio, VideoError> {
            let mut e = codec::context::Context::new_with_codec(c).encoder().audio().map_err(err)?;
            e.set_rate(AUDIO_RATE as i32);
            e.set_channel_layout(ChannelLayout::STEREO);
            e.set_format(format);
            e.set_time_base(Rational(1, AUDIO_RATE as i32));
            e.set_bit_rate(192_000);
            if global_header {
                e.set_flags(codec::Flags::GLOBAL_HEADER);
            }
            let mut o = Dictionary::new();
            o.set("strict", "experimental");
            e.open_with(o).map_err(err)
        })();
        match attempt {
            Ok(e) => return Ok((e, c, format)),
            Err(e) => reasons.push(format!("{name}: {e}")),
        }
    }
    Err(VideoError::Ffmpeg(projekt_i18n::t!("export.error.no_audio_encoder", tried = reasons.join(" ; "))))
}

impl VideoEncoder {
    pub fn create(settings: &EncodeSettings) -> Result<Self, VideoError> {
        init();
        if settings.width < 2 || settings.height < 2 || !settings.width.is_multiple_of(2) || !settings.height.is_multiple_of(2) {
            return Err(VideoError::Ffmpeg(projekt_i18n::t!(
                "export.error.odd_size",
                width = settings.width,
                height = settings.height
            )));
        }
        if let Some(parent) = settings.path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(err)?;
        }
        let mut output = ff::format::output(&settings.path).map_err(|e| {
            VideoError::Ffmpeg(projekt_i18n::t!("export.error.write", path = settings.path.display(), error = e))
        })?;
        let global_header = output.format().flags().contains(ff::format::Flags::GLOBAL_HEADER);
        let (venc, vcodec, name, hw) = open_video(candidates(settings.codec), settings, global_header)?;
        let index = {
            let mut s = output.add_stream(vcodec).map_err(err)?;
            s.set_parameters(&venc);
            s.set_time_base(Rational(1, settings.fps.max(1) as i32));
            s.index()
        };
        let webm = settings.path.extension().is_some_and(|e| e.eq_ignore_ascii_case("webm"));
        let audio = if settings.audio {
            let (aenc, acodec, format) = open_audio(webm, global_header)?;
            let aindex = {
                let mut s = output.add_stream(acodec).map_err(err)?;
                s.set_parameters(&aenc);
                s.set_time_base(Rational(1, AUDIO_RATE as i32));
                s.index()
            };
            let variable = acodec.capabilities().contains(codec::capabilities::Capabilities::VARIABLE_FRAME_SIZE);
            let frame_size = match aenc.frame_size() as usize {
                0 if variable => 1024,
                0 => 1024,
                n => n,
            };
            Some(AudioStream { encoder: aenc, index: aindex, time_base: Rational(1, 1), format, frame_size, pending: Vec::new(), pts: 0 })
        } else {
            None
        };
        let mp4 = settings.path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
            ["mp4", "mov", "m4v"].contains(&e.to_ascii_lowercase().as_str())
        });
        if settings.fragmented && mp4 {
            let mut o = Dictionary::new();
            o.set("movflags", "+frag_keyframe+empty_moov+default_base_moof");
            output.write_header_with(o).map_err(err)?;
        } else {
            output.write_header().map_err(err)?;
        }
        let video_tb = output.stream(index).map(|s| s.time_base()).ok_or_else(|| err("stream"))?;
        let audio = audio.map(|mut a| {
            a.time_base = output.stream(a.index).map(|s| s.time_base()).unwrap_or(Rational(1, AUDIO_RATE as i32));
            a
        });
        let (w, h) = (settings.width, settings.height);
        let target = if hw.is_some() { Pixel::NV12 } else { venc.format() };
        let mut scaler = scaling::Context::get(Pixel::RGBA, w, h, target, w, h, scaling::Flags::BILINEAR).map_err(err)?;
        unsafe {
            // RGBA (full range) to BT.709 limited range.
            let bt709 = ffi::sws_getCoefficients(ffi::SWS_CS_ITU709);
            ffi::sws_setColorspaceDetails(scaler.as_mut_ptr(), bt709, 1, bt709, 0, 0, 1 << 16, 1 << 16);
        }
        let mut converted = AvFrame::new(target, w, h);
        converted.set_color_space(ff::color::Space::BT709);
        converted.set_color_range(ff::color::Range::MPEG);
        Ok(Self {
            output,
            video: VideoStream {
                encoder: venc,
                index,
                time_base: video_tb,
                tick: Rational(1, settings.fps.max(1) as i32),
                name,
                hw,
                scaler,
                rgba: AvFrame::new(Pixel::RGBA, w, h),
                converted,
            },
            audio,
            finished: false,
        })
    }

    fn drain_video(&mut self) -> Result<(), VideoError> {
        let mut packet = Packet::empty();
        let v = &mut self.video;
        while received(v.encoder.receive_packet(&mut packet))? {
            packet.set_stream(v.index);
            if packet.duration() <= 0 {
                // One frame per tick: the file then lasts exactly `frames / fps`.
                packet.set_duration(1);
            }
            packet.rescale_ts(v.tick, v.time_base);
            packet.write_interleaved(&mut self.output).map_err(err)?;
        }
        Ok(())
    }

    fn drain_audio(&mut self) -> Result<(), VideoError> {
        let Some(a) = self.audio.as_mut() else { return Ok(()) };
        let mut packet = Packet::empty();
        while received(a.encoder.receive_packet(&mut packet))? {
            packet.set_stream(a.index);
            packet.rescale_ts(Rational(1, AUDIO_RATE as i32), a.time_base);
            packet.write_interleaved(&mut self.output).map_err(err)?;
        }
        Ok(())
    }

    /// Encodes the pending samples by whole frames (`all`: the last, shorter one too).
    fn encode_audio(&mut self, all: bool) -> Result<(), VideoError> {
        loop {
            let Some(a) = self.audio.as_mut() else { return Ok(()) };
            let available = a.pending.len() / 2;
            let n = if available >= a.frame_size { a.frame_size } else if all && available > 0 { available } else { break };
            let mut frame = AvAudio::new(a.format, n, ChannelLayout::STEREO);
            frame.set_rate(AUDIO_RATE);
            let samples: Vec<f32> = a.pending.drain(..n * 2).collect();
            match a.format {
                Sample::F32(sample::Type::Planar) => {
                    for ch in 0..2 {
                        let plane = frame.plane_mut::<f32>(ch);
                        for (i, p) in plane.iter_mut().take(n).enumerate() {
                            *p = samples[i * 2 + ch];
                        }
                    }
                }
                Sample::F32(sample::Type::Packed) => {
                    let data = frame.data_mut(0);
                    for (i, s) in samples.iter().enumerate() {
                        data[i * 4..i * 4 + 4].copy_from_slice(&s.to_le_bytes());
                    }
                }
                Sample::I16(sample::Type::Packed) => {
                    let data = frame.data_mut(0);
                    for (i, s) in samples.iter().enumerate() {
                        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
                        data[i * 2..i * 2 + 2].copy_from_slice(&v.to_le_bytes());
                    }
                }
                _ => {
                    for ch in 0..2 {
                        let data = frame.data_mut(ch);
                        for i in 0..n {
                            let v = (samples[i * 2 + ch].clamp(-1.0, 1.0) * 32767.0).round() as i16;
                            data[i * 2..i * 2 + 2].copy_from_slice(&v.to_le_bytes());
                        }
                    }
                }
            }
            frame.set_pts(Some(a.pts));
            a.pts += n as i64;
            a.encoder.send_frame(&frame).map_err(err)?;
            self.drain_audio()?;
        }
        Ok(())
    }
}

impl Sink for VideoEncoder {
    fn video(&mut self, rgba: &[u8], pts: i64) -> Result<(), VideoError> {
        let v = &mut self.video;
        let (w, h) = (v.rgba.width() as usize, v.rgba.height() as usize);
        if rgba.len() < w * h * 4 {
            return Err(err("frame size"));
        }
        let stride = v.rgba.stride(0);
        let data = v.rgba.data_mut(0);
        for y in 0..h {
            data[y * stride..y * stride + w * 4].copy_from_slice(&rgba[y * w * 4..(y + 1) * w * 4]);
        }
        v.scaler.run(&v.rgba, &mut v.converted).map_err(err)?;
        v.converted.set_color_space(ff::color::Space::BT709);
        v.converted.set_color_range(ff::color::Range::MPEG);
        if let Some(hw) = &v.hw {
            unsafe {
                let mut frame = ffi::av_frame_alloc();
                if frame.is_null() {
                    return Err(err("av_frame_alloc"));
                }
                let r = ffi::av_hwframe_get_buffer(hw.frames, frame, 0);
                let r = if r < 0 { r } else { ffi::av_hwframe_transfer_data(frame, v.converted.as_ptr(), 0) };
                if r < 0 {
                    ffi::av_frame_free(&mut frame);
                    return Err(err(ff::Error::from(r)));
                }
                let mut f = AvFrame::wrap(frame);
                f.set_pts(Some(pts));
                v.encoder.send_frame(&f).map_err(err)?;
            }
        } else {
            v.converted.set_pts(Some(pts));
            v.encoder.send_frame(&v.converted).map_err(err)?;
        }
        self.drain_video()
    }

    fn audio(&mut self, stereo: &[f32]) -> Result<(), VideoError> {
        if let Some(a) = self.audio.as_mut() {
            a.pending.extend_from_slice(stereo);
            self.encode_audio(false)?;
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<(), VideoError> {
        if self.finished {
            return Ok(());
        }
        self.finished = true;
        self.video.encoder.send_eof().map_err(err)?;
        self.drain_video()?;
        if self.audio.is_some() {
            self.encode_audio(true)?;
            if let Some(a) = self.audio.as_mut() {
                a.encoder.send_eof().map_err(err)?;
            }
            self.drain_audio()?;
        }
        self.output.write_trailer().map_err(err)
    }

    fn encoder(&self) -> String {
        self.video.name.clone()
    }
}

impl Drop for VideoEncoder {
    fn drop(&mut self) {
        // A recording stopped by an error still gets a readable file when possible.
        let _ = self.finish();
    }
}

/// Encoders of `codec` that open on this machine, tried at 256x144 into a null muxer.
pub fn probe(codec: Codec) -> Vec<String> {
    init();
    let settings = EncodeSettings {
        path: std::path::PathBuf::new(),
        codec,
        width: 256,
        height: 144,
        fps: 30,
        bitrate_mbps: 1.0,
        audio: false,
        fragmented: false,
    };
    candidates(codec)
        .iter()
        .filter(|n| open_video(&[n], &settings, false).is_ok())
        .map(|n| n.to_string())
        .collect()
}

