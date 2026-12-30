//! Greyscale video writer for computed depth (`ffmpeg` feature).
//!
//! The ordinary export ([`crate::encoder`]) takes 8-bit RGBA at a whole number of frames per second.
//! A depth map drives a relief or a blur: 8 bits show as terraces, and a depth video must follow
//! its source to the frame, whatever its rate (23.976, variable...). This writer takes 16-bit grey
//! values and explicit timestamps, and writes ProRes 422 HQ (10 bits, every frame a key frame, so
//! seeking is exact) in a QuickTime `.mov` file. The encoder is native to every ffmpeg build.

use std::path::Path;

use ff::ffi;
use ff::format::Pixel;
use ff::util::frame::video::Video as AvFrame;
use ff::{Dictionary, Packet, Rational, codec, encoder};
use ffmpeg_next as ff;

use crate::VideoError;

fn err(e: impl std::fmt::Display) -> VideoError {
    VideoError::Ffmpeg(e.to_string())
}

/// Smallest precision of the timestamps written, in ticks per second: the length of the last frame
/// then matches the source to a hundredth of a millisecond.
const TICKS: i64 = 90_000;

/// A greyscale video being written.
pub struct GrayWriter {
    output: ff::format::context::Output,
    encoder: encoder::Video,
    frame: AvFrame,
    /// Seconds per tick of the timestamps, as a fraction.
    tick: Rational,
    stream_base: Rational,
    /// Timestamps given to the encoder and whose packet is not written yet, with their duration.
    last: Option<i64>,
    pending: Option<Packet>,
}

// The ffmpeg contexts are only used by the thread that owns the writer.
unsafe impl Send for GrayWriter {}

/// Time base of the file for a source of time base `source`: a whole division of it, so that every
/// source timestamp is exact.
fn fine_time_base(source: (i32, i32)) -> Rational {
    let (num, den) = (i64::from(source.0.max(1)), i64::from(source.1.max(1)));
    let factor = ((TICKS * num + den - 1) / den).max(1);
    match i32::try_from(den * factor) {
        Ok(d) => Rational(num as i32, d),
        Err(_) => Rational(num as i32, den as i32),
    }
}

/// Width over height of the pixels of a `size` picture shown with the ratio of `display`.
fn pixel_ratio(size: (u32, u32), display: (u32, u32)) -> Rational {
    let (mut a, mut b) = (u64::from(display.0.max(1)) * u64::from(size.1), u64::from(display.1.max(1)) * u64::from(size.0));
    let gcd = {
        let (mut x, mut y) = (a, b);
        while y != 0 {
            (x, y) = (y, x % y);
        }
        x.max(1)
    };
    (a, b) = (a / gcd, b / gcd);
    while a.max(b) > i32::MAX as u64 {
        (a, b) = ((a / 2).max(1), (b / 2).max(1));
    }
    Rational(a as i32, b as i32)
}

impl GrayWriter {
    /// Opens `path` (a `.mov` file). `time_base`: the one of the source, in seconds per tick.
    /// `fps`: average rate, only announced to the readers. `display`: size of the picture it goes
    /// with, whose exact ratio is kept by the shape of the pixels.
    pub fn create(path: &Path, (width, height): (u32, u32), display: (u32, u32), time_base: (i32, i32), fps: f64) -> Result<Self, VideoError> {
        ff::init().map_err(err)?;
        ff::util::log::set_level(ff::util::log::Level::Error);
        if width < 2 || height < 2 || !width.is_multiple_of(2) || !height.is_multiple_of(2) {
            return Err(err(projekt_i18n::t!("export.error.odd_size", width = width, height = height)));
        }
        let write_error = |e: ff::Error| err(projekt_i18n::t!("export.error.write", path = path.display(), error = e));
        let mut output = ff::format::output_as(path, "mov").map_err(write_error)?;
        let global_header = output.format().flags().contains(ff::format::Flags::GLOBAL_HEADER);
        let codec = encoder::find_by_name("prores_ks")
            .ok_or_else(|| err(projekt_i18n::t!("export.error.no_encoder", tried = "prores_ks")))?;
        let tick = fine_time_base(time_base);
        let mut e = codec::context::Context::new_with_codec(codec).encoder().video().map_err(err)?;
        e.set_width(width);
        e.set_height(height);
        e.set_format(Pixel::YUV422P10LE);
        e.set_aspect_ratio(pixel_ratio((width, height), display));
        e.set_time_base(tick);
        if fps.is_finite() && fps > 0.0 {
            e.set_frame_rate(Some(Rational((fps * 1000.0).round() as i32, 1000)));
        }
        e.set_colorspace(ff::color::Space::BT709);
        e.set_color_range(ff::color::Range::MPEG);
        e.set_color_primaries(ff::color::Primaries::BT709);
        e.set_color_transfer_characteristic(ff::color::TransferCharacteristic::BT709);
        if global_header {
            e.set_flags(codec::Flags::GLOBAL_HEADER);
        }
        let mut options = Dictionary::new();
        // HQ, with a generous size per macroblock: a small grey picture stays small anyway.
        options.set("profile", "3");
        options.set("bits_per_mb", "4000");
        options.set("vendor", "apl0");
        let encoder = e.open_with(options).map_err(err)?;
        let index = {
            let mut s = output.add_stream(codec).map_err(err)?;
            s.set_parameters(&encoder);
            s.set_time_base(tick);
            s.index()
        };
        output.write_header().map_err(write_error)?;
        let stream_base = output.stream(index).map(|s| s.time_base()).ok_or_else(|| err("stream"))?;
        let mut frame = AvFrame::new(Pixel::YUV422P10LE, width, height);
        frame.set_color_space(ff::color::Space::BT709);
        frame.set_color_range(ff::color::Range::MPEG);
        for plane in 1..3 {
            for sample in frame.data_mut(plane).as_chunks_mut::<2>().0 {
                *sample = 512u16.to_le_bytes();
            }
        }
        Ok(Self { output, encoder, frame, tick, stream_base, last: None, pending: None })
    }

    fn ticks(&self, seconds: f64) -> i64 {
        (seconds * f64::from(self.tick.1) / f64::from(self.tick.0)).round() as i64
    }

    /// Adds a frame shown from `seconds` on: `width * height` values, 0 black to 65535 white.
    pub fn write(&mut self, gray: &[u16], seconds: f64) -> Result<(), VideoError> {
        let (w, h) = (self.frame.width() as usize, self.frame.height() as usize);
        if gray.len() != w * h {
            return Err(err("frame size"));
        }
        let pts = self.ticks(seconds).max(self.last.map_or(0, |l| l + 1));
        let stride = self.frame.stride(0);
        let data = self.frame.data_mut(0);
        for (y, row) in gray.chunks_exact(w).enumerate() {
            for (d, v) in data[y * stride..][..w * 2].as_chunks_mut::<2>().0.iter_mut().zip(row) {
                // 10-bit limited range: 64 to 940.
                *d = (64 + ((u32::from(*v) * 876 + 32_767) / 65_535) as u16).to_le_bytes();
            }
        }
        self.frame.set_pts(Some(pts));
        self.encoder.send_frame(&self.frame).map_err(err)?;
        self.last = Some(pts);
        self.drain()
    }

    /// Writes the packets of the encoder. Each one waits for the next, which gives its duration.
    fn drain(&mut self) -> Result<(), VideoError> {
        loop {
            let mut packet = Packet::empty();
            match self.encoder.receive_packet(&mut packet) {
                Ok(()) => {
                    packet.set_stream(0);
                    let start = packet.pts().unwrap_or_default();
                    if let Some(previous) = self.pending.replace(packet) {
                        self.write_packet(previous, start)?;
                    }
                }
                Err(ff::Error::Eof) => return Ok(()),
                Err(ff::Error::Other { errno }) if errno == ff::error::EAGAIN => return Ok(()),
                Err(e) => return Err(err(e)),
            }
        }
    }

    fn write_packet(&mut self, mut packet: Packet, end: i64) -> Result<(), VideoError> {
        packet.set_duration((end - packet.pts().unwrap_or_default()).max(1));
        packet.rescale_ts(self.tick, self.stream_base);
        packet.write_interleaved(&mut self.output).map_err(err)
    }

    /// Closes the file; the last frame lasts until `end` (seconds).
    pub fn finish(mut self, end: f64) -> Result<(), VideoError> {
        self.encoder.send_eof().map_err(err)?;
        self.drain()?;
        if let Some(packet) = self.pending.take() {
            let end = self.ticks(end);
            self.write_packet(packet, end)?;
        }
        self.output.write_trailer().map_err(err)?;
        // The trailer is buffered: a full disk only shows here.
        let r = unsafe {
            let pb = (*self.output.as_mut_ptr()).pb;
            if pb.is_null() { 0 } else { ffi::avio_flush(pb); (*pb).error }
        };
        if r < 0 { Err(err(ff::Error::from(r))) } else { Ok(()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DecoderOptions, HwBackend, VideoDecoder};

    #[test]
    fn time_bases_divide_the_source_one() {
        assert_eq!(fine_time_base((1, 30)), Rational(1, 90_000));
        assert_eq!(fine_time_base((1001, 24_000)), Rational(1001, 24_000 * 3754));
        assert_eq!(fine_time_base((1, 90_000)), Rational(1, 90_000));
    }

    #[test]
    fn the_pixels_give_back_the_exact_ratio() {
        assert_eq!(pixel_ratio((672, 378), (1920, 1080)), Rational(1, 1));
        assert_eq!(pixel_ratio((700, 378), (1998, 1080)), Rational(999, 1000));
    }

    /// Slow ramp, the worst case for terraces: what is read back stays within a 10-bit step or two
    /// and keeps far more levels than an 8-bit video. The timestamps and the length are kept.
    #[test]
    fn a_slow_ramp_keeps_its_levels_and_its_timing() {
        let path = std::env::temp_dir().join(format!("projekt-gray-{}.mov", std::process::id()));
        let (w, h) = (672u32, 128u32);
        let gray: Vec<u16> = (0..h).flat_map(|_| (0..w).map(|x| (20_000 + x * 20) as u16)).collect();
        let times = [0.0, 1001.0 / 24_000.0, 2.0 * 1001.0 / 24_000.0, 0.2];
        let mut writer = GrayWriter::create(&path, (w, h), (1345, 256), (1, 24_000), 23.976).unwrap();
        for t in times {
            writer.write(&gray, t).unwrap();
        }
        writer.finish(0.26).unwrap();
        let mut decoder = VideoDecoder::open(&path, DecoderOptions { hw: HwBackend::Software, ..Default::default() }).unwrap();
        assert!((decoder.info().duration - 0.26).abs() < 1e-4, "{}", decoder.info().duration);
        assert!((decoder.info().sar - 1345.0 * 128.0 / (256.0 * 672.0)).abs() < 1e-6, "{}", decoder.info().sar);
        for t in times {
            let f = decoder.next_frame().unwrap().expect("a frame");
            assert!((f.pts_seconds.unwrap() - t).abs() < 1e-5, "{:?} for {t}", f.pts_seconds);
            assert_eq!(f.unit, 1024.0, "10 bits");
            let luma: Vec<f32> = f.data[..(w * h * 2) as usize].as_chunks::<2>().0.iter().map(|b| (f32::from(u16::from_le_bytes(*b)) - 64.0) / 876.0).collect();
            let worst = luma.iter().zip(&gray).map(|(a, b)| (a - f32::from(*b) / 65_535.0).abs()).fold(0.0, f32::max);
            assert!(worst < 2.5 / 876.0, "error {worst}");
            let levels: std::collections::BTreeSet<u32> = luma.iter().map(|v| (v * 876.0).round() as u32).collect();
            assert!(levels.len() > 150, "{} levels (an 8-bit video has 45)", levels.len());
        }
        assert!(decoder.next_frame().unwrap().is_none());
        drop(decoder);
        let _ = std::fs::remove_file(&path);
    }
}
