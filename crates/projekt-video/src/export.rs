//! Video file writing: live recording (`output.file`) and offline export (docs/export-video.md).
//!
//! - [`Codec`]: what the user asks for (H.264, HEVC, AV1, VP9, ProRes, PNG sequence). Each codec
//!   has a list of ffmpeg encoders tried in order, hardware first (NVENC, QSV, AMF, VAAPI), then
//!   the free software encoders of the LGPL build ([`candidates`]).
//! - [`open_sink`]: opens the destination, a [`Sink`] that takes RGBA8 frames and stereo
//!   samples. PNG sequences need no ffmpeg; the other codecs need the `ffmpeg` feature.
//! - [`Recorder`]: a sink on a dedicated thread. The render thread hands it frames without ever
//!   waiting ([`Recorder::try_video`]); the offline export waits instead ([`Recorder::video`]).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use crate::VideoError;

/// Sample rate of every audio track written (48 kHz stereo, accepted by AAC and Opus).
pub const AUDIO_RATE: u32 = 48_000;

/// Codec asked for. The index is the value of the `codec` parameter of `output.file`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Codec {
    /// H.264 (hardware, else software), then HEVC hardware, AV1 software, MPEG-4 part 2.
    Auto,
    H264,
    Hevc,
    Av1,
    Vp9,
    /// ProRes 422 (editing), in a `.mov`.
    ProRes,
    /// One PNG file per frame in a folder (and `audio.wav` beside them).
    Png,
}

impl Codec {
    pub const ALL: [Codec; 7] = [Codec::Auto, Codec::H264, Codec::Hevc, Codec::Av1, Codec::Vp9, Codec::ProRes, Codec::Png];

    /// Codec of the parameter value `index` (out of range: automatic).
    pub fn from_index(index: i32) -> Self {
        usize::try_from(index).ok().and_then(|i| Self::ALL.get(i).copied()).unwrap_or(Codec::Auto)
    }

    /// Short name, used on the command line (`--codec`).
    pub fn name(self) -> &'static str {
        match self {
            Codec::Auto => "auto",
            Codec::H264 => "h264",
            Codec::Hevc => "hevc",
            Codec::Av1 => "av1",
            Codec::Vp9 => "vp9",
            Codec::ProRes => "prores",
            Codec::Png => "png",
        }
    }

    /// Codec of a short name (`h264`, `hevc`/`h265`, `av1`, `vp9`, `prores`, `png`, `auto`).
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "auto" => Some(Codec::Auto),
            "h264" | "avc" => Some(Codec::H264),
            "hevc" | "h265" => Some(Codec::Hevc),
            "av1" => Some(Codec::Av1),
            "vp9" => Some(Codec::Vp9),
            "prores" => Some(Codec::ProRes),
            "png" => Some(Codec::Png),
            _ => None,
        }
    }

    /// Default codec of an output path, by its extension: `.webm` VP9, `.mov` ProRes, `.png` or
    /// no extension a PNG sequence, anything else automatic.
    pub fn for_path(path: &Path) -> Self {
        match path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref() {
            Some("webm") => Codec::Vp9,
            Some("mov") => Codec::ProRes,
            Some("png") | None => Codec::Png,
            _ => Codec::Auto,
        }
    }

    /// Container extension used when the file name is generated (recording).
    pub fn extension(self) -> &'static str {
        match self {
            Codec::Vp9 => "webm",
            Codec::ProRes => "mov",
            Codec::Png => "",
            _ => "mp4",
        }
    }
}

/// ffmpeg encoders tried for `codec`, in order: hardware first, then software.
pub fn candidates(codec: Codec) -> &'static [&'static str] {
    const H264: &[&str] = &["h264_nvenc", "h264_qsv", "h264_amf", "h264_vaapi", "libx264", "libopenh264"];
    const HEVC: &[&str] = &["hevc_nvenc", "hevc_qsv", "hevc_amf", "hevc_vaapi", "libx265", "libkvazaar"];
    const AV1: &[&str] = &["av1_nvenc", "av1_qsv", "av1_amf", "av1_vaapi", "libsvtav1", "libaom-av1", "librav1e"];
    const VP9: &[&str] = &["vp9_qsv", "vp9_vaapi", "libvpx-vp9"];
    const PRORES: &[&str] = &["prores_ks", "prores"];
    const AUTO: &[&str] = &[
        "h264_nvenc", "h264_qsv", "h264_amf", "h264_vaapi", "libx264", "libopenh264", "hevc_nvenc", "hevc_qsv",
        "hevc_amf", "hevc_vaapi", "libsvtav1", "mpeg4",
    ];
    match codec {
        Codec::Auto => AUTO,
        Codec::H264 => H264,
        Codec::Hevc => HEVC,
        Codec::Av1 => AV1,
        Codec::Vp9 => VP9,
        Codec::ProRes => PRORES,
        Codec::Png => &[],
    }
}

/// True for a hardware encoder name (NVENC, QSV, AMF, VAAPI).
pub fn is_hardware(encoder: &str) -> bool {
    ["_nvenc", "_qsv", "_amf", "_vaapi"].iter().any(|s| encoder.ends_with(s))
}

/// What to write and how.
#[derive(Clone, Debug)]
pub struct EncodeSettings {
    /// Video file, or folder of a PNG sequence.
    pub path: PathBuf,
    pub codec: Codec,
    pub width: u32,
    pub height: u32,
    /// Frames per second (time base of the video: one tick per frame).
    pub fps: u32,
    /// Video bit rate in megabits per second (0: chosen from the size and the rate).
    pub bitrate_mbps: f32,
    /// True to write a stereo audio track at [`AUDIO_RATE`].
    pub audio: bool,
    /// Fragmented MP4 / MOV (live recording): the file stays readable if Projekt stops before
    /// closing it.
    pub fragmented: bool,
}

impl EncodeSettings {
    /// Bit rate in bits per second: the requested one, or about 0.08 bit per pixel.
    pub fn bitrate(&self) -> usize {
        if self.bitrate_mbps > 0.0 {
            (self.bitrate_mbps as f64 * 1e6) as usize
        } else {
            (f64::from(self.width) * f64::from(self.height) * f64::from(self.fps.max(1)) * 0.08).max(1e6) as usize
        }
    }
}

/// Destination of frames and samples, used on one thread.
pub trait Sink {
    /// Writes an RGBA8 frame (`width * height * 4` bytes, rows without padding) at the
    /// timestamp `pts`, counted in frames since the start.
    fn video(&mut self, rgba: &[u8], pts: i64) -> Result<(), VideoError>;
    /// Writes interleaved stereo samples (left, right) at [`AUDIO_RATE`].
    fn audio(&mut self, stereo: &[f32]) -> Result<(), VideoError>;
    /// Flushes the encoders and closes the file.
    fn finish(&mut self) -> Result<(), VideoError>;
    /// Encoder used (`h264_nvenc`, `png`...).
    fn encoder(&self) -> String;
}

/// Opens the destination of `settings`: a PNG sequence, or a video file through ffmpeg.
pub fn open_sink(settings: &EncodeSettings) -> Result<Box<dyn Sink>, VideoError> {
    if settings.codec == Codec::Png {
        return Ok(Box::new(PngSequence::create(settings)?));
    }
    #[cfg(feature = "ffmpeg")]
    {
        Ok(Box::new(crate::encoder::VideoEncoder::create(settings)?))
    }
    #[cfg(not(feature = "ffmpeg"))]
    {
        Err(VideoError::Ffmpeg(projekt_i18n::t!("export.error.no_ffmpeg")))
    }
}

/// Encoders of `codec` that open on this machine (each one is tried on a small frame).
/// Without the `ffmpeg` feature, only the PNG sequence is available.
pub fn available_encoders(codec: Codec) -> Vec<String> {
    if codec == Codec::Png {
        return vec!["png".into()];
    }
    #[cfg(feature = "ffmpeg")]
    {
        crate::encoder::probe(codec)
    }
    #[cfg(not(feature = "ffmpeg"))]
    {
        Vec::new()
    }
}

/// PNG sequence: `frame_000000.png`... in a folder, the sound in `audio.wav` (16-bit PCM).
struct PngSequence {
    folder: PathBuf,
    width: u32,
    height: u32,
    audio: Option<Vec<i16>>,
}

/// Folder of a PNG sequence written to `path`: `name.png` gives `name/`, any other path is the folder.
pub fn png_folder(path: &Path) -> PathBuf {
    match path.extension() {
        Some(e) if e.eq_ignore_ascii_case("png") => path.with_extension(""),
        _ => path.to_path_buf(),
    }
}

/// Removes what a failed or cancelled PNG export wrote. When the export created the folder, the
/// whole folder goes. Otherwise the folder predates the export: only the frames and `audio.wav`
/// written by the sequence are removed, never the other files of the folder.
pub fn remove_png_output(path: &Path, created_folder: bool) -> std::io::Result<()> {
    let folder = png_folder(path);
    if created_folder {
        return std::fs::remove_dir_all(folder);
    }
    for entry in std::fs::read_dir(&folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let is_frame = name.strip_prefix("frame_").and_then(|rest| rest.strip_suffix(".png")).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if is_frame || name == "audio.wav" {
            std::fs::remove_file(entry.path())?;
        }
    }
    Ok(())
}

impl PngSequence {
    fn create(settings: &EncodeSettings) -> Result<Self, VideoError> {
        let folder = png_folder(&settings.path);
        std::fs::create_dir_all(&folder).map_err(|e| io_error(&folder, e))?;
        Ok(Self { folder, width: settings.width, height: settings.height, audio: settings.audio.then(Vec::new) })
    }
}

fn io_error(path: &Path, e: impl std::fmt::Display) -> VideoError {
    VideoError::Ffmpeg(projekt_i18n::t!("export.error.write", path = path.display(), error = e))
}

impl Sink for PngSequence {
    fn video(&mut self, rgba: &[u8], pts: i64) -> Result<(), VideoError> {
        let path = self.folder.join(format!("frame_{:06}.png", pts.max(0)));
        image::save_buffer_with_format(&path, rgba, self.width, self.height, image::ExtendedColorType::Rgba8, image::ImageFormat::Png)
            .map_err(|e| io_error(&path, e))
    }

    fn audio(&mut self, stereo: &[f32]) -> Result<(), VideoError> {
        if let Some(a) = self.audio.as_mut() {
            a.extend(stereo.iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0).round() as i16));
        }
        Ok(())
    }

    fn finish(&mut self) -> Result<(), VideoError> {
        if let Some(samples) = self.audio.take() {
            let path = self.folder.join("audio.wav");
            std::fs::write(&path, wav_bytes(&samples, AUDIO_RATE)).map_err(|e| io_error(&path, e))?;
        }
        Ok(())
    }

    fn encoder(&self) -> String {
        "png".into()
    }
}

/// 16-bit stereo PCM WAV file of `samples` (interleaved).
pub fn wav_bytes(samples: &[i16], rate: u32) -> Vec<u8> {
    let data = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    for s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

enum Message {
    Video(Vec<u8>, i64),
    Audio(Vec<f32>),
    Finish,
}

/// State of a [`Recorder`], read without waiting.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RecorderStatus {
    /// Encoder in use, once the file is open.
    pub encoder: Option<String>,
    /// Frames written to the file.
    pub frames: u64,
    /// First error (open, encoding, writing): the recording stops there.
    pub error: Option<String>,
    /// True once the file is closed.
    pub finished: bool,
}

struct Shared {
    status: Mutex<RecorderStatus>,
    /// Video frames handed over and not written yet.
    pending: AtomicUsize,
    frames: AtomicU64,
}

/// Maximum number of video frames waiting for the encoder thread: beyond it,
/// [`Recorder::try_video`] drops the frame (counted by the caller).
pub const PENDING_FRAMES: usize = 6;

/// A [`Sink`] on a dedicated thread (see the module documentation).
pub struct Recorder {
    tx: Sender<Message>,
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Recorder {
    /// Starts the thread, which opens the destination: [`Recorder::status`] then gives the
    /// encoder, or the error.
    pub fn start(settings: EncodeSettings) -> Self {
        let shared = Arc::new(Shared {
            status: Mutex::new(RecorderStatus::default()),
            pending: AtomicUsize::new(0),
            frames: AtomicU64::new(0),
        });
        let (tx, rx) = mpsc::channel();
        let s = shared.clone();
        let thread = std::thread::Builder::new().name("projekt-recorder".into()).spawn(move || run(settings, rx, &s));
        let thread = match thread {
            Ok(t) => Some(t),
            Err(e) => {
                shared.status.lock().unwrap_or_else(|p| p.into_inner()).error = Some(e.to_string());
                None
            }
        };
        Self { tx, shared, thread }
    }

    /// Hands a frame over without waiting. False when the encoder is behind (frame dropped)
    /// or stopped.
    pub fn try_video(&self, rgba: Vec<u8>, pts: i64) -> bool {
        if self.shared.pending.load(Ordering::Acquire) >= PENDING_FRAMES || self.failed() {
            return false;
        }
        self.shared.pending.fetch_add(1, Ordering::AcqRel);
        self.tx.send(Message::Video(rgba, pts)).is_ok()
    }

    /// Hands a frame over, waiting while the encoder is behind (offline export).
    pub fn video(&self, rgba: Vec<u8>, pts: i64) -> Result<(), String> {
        while self.shared.pending.load(Ordering::Acquire) >= PENDING_FRAMES {
            if let Some(e) = self.status().error {
                return Err(e);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        if let Some(e) = self.status().error {
            return Err(e);
        }
        self.shared.pending.fetch_add(1, Ordering::AcqRel);
        self.tx.send(Message::Video(rgba, pts)).map_err(|e| e.to_string())
    }

    /// Hands interleaved stereo samples over (never waits, never dropped).
    pub fn audio(&self, stereo: Vec<f32>) {
        let _ = self.tx.send(Message::Audio(stereo));
    }

    fn failed(&self) -> bool {
        self.shared.status.lock().unwrap_or_else(|p| p.into_inner()).error.is_some()
    }

    pub fn status(&self) -> RecorderStatus {
        let mut s = self.shared.status.lock().unwrap_or_else(|p| p.into_inner()).clone();
        s.frames = self.shared.frames.load(Ordering::Acquire);
        s
    }

    /// Asks the thread to close the file, without waiting (the live recording stops).
    pub fn stop(&mut self) {
        let _ = self.tx.send(Message::Finish);
        self.thread = None;
    }

    /// Closes the file and waits for the thread (offline export).
    pub fn finish(mut self) -> RecorderStatus {
        let _ = self.tx.send(Message::Finish);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        self.status()
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.tx.send(Message::Finish);
    }
}

fn run(settings: EncodeSettings, rx: Receiver<Message>, shared: &Shared) {
    let fail = |e: String| {
        let mut s = shared.status.lock().unwrap_or_else(|p| p.into_inner());
        if s.error.is_none() {
            s.error = Some(e);
        }
    };
    let mut sink = match open_sink(&settings) {
        Ok(s) => s,
        Err(e) => {
            fail(e.to_string());
            shared.status.lock().unwrap_or_else(|p| p.into_inner()).finished = true;
            // Keep draining so that the senders never block on a dead thread.
            for m in rx {
                if let Message::Video(..) = m {
                    shared.pending.fetch_sub(1, Ordering::AcqRel);
                }
            }
            return;
        }
    };
    shared.status.lock().unwrap_or_else(|p| p.into_inner()).encoder = Some(sink.encoder());
    let mut broken = false;
    for m in rx.iter() {
        match m {
            Message::Video(data, pts) => {
                if !broken {
                    match sink.video(&data, pts) {
                        Ok(()) => {
                            shared.frames.fetch_add(1, Ordering::AcqRel);
                        }
                        Err(e) => {
                            broken = true;
                            fail(e.to_string());
                        }
                    }
                }
                shared.pending.fetch_sub(1, Ordering::AcqRel);
            }
            Message::Audio(samples) => {
                if !broken && let Err(e) = sink.audio(&samples) {
                    broken = true;
                    fail(e.to_string());
                }
            }
            Message::Finish => break,
        }
    }
    if let Err(e) = sink.finish() {
        fail(e.to_string());
    }
    drop(sink);
    shared.status.lock().unwrap_or_else(|p| p.into_inner()).finished = true;
}

/// File name of a recording: `<name>-YYYYMMDD-HHMMSS.<extension>` (local time is not known
/// without a time zone database: the time is UTC, marked by a final `Z`).
pub fn timestamped_name(name: &str, codec: Codec, unix_seconds: u64) -> String {
    let (y, mo, d, h, mi, s) = civil_from_unix(unix_seconds);
    let base = if name.trim().is_empty() { "projekt" } else { name.trim() };
    let stamp = format!("{base}-{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}Z");
    match codec.extension() {
        "" => stamp,
        ext => format!("{stamp}.{ext}"),
    }
}

/// UTC calendar date and time of a Unix timestamp (algorithm of Howard Hinnant).
fn civil_from_unix(t: u64) -> (i64, u32, u32, u32, u32, u32) {
    let days = (t / 86_400) as i64;
    let rem = t % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d, (rem / 3600) as u32, (rem / 60 % 60) as u32, (rem % 60) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codecs_by_name_index_and_path() {
        for c in Codec::ALL {
            assert_eq!(Codec::parse(c.name()), Some(c));
        }
        assert_eq!(Codec::from_index(2), Codec::Hevc);
        assert_eq!(Codec::from_index(99), Codec::Auto);
        assert_eq!(Codec::for_path(Path::new("a.webm")), Codec::Vp9);
        assert_eq!(Codec::for_path(Path::new("a.MOV")), Codec::ProRes);
        assert_eq!(Codec::for_path(Path::new("frames")), Codec::Png);
        assert_eq!(Codec::for_path(Path::new("a.mp4")), Codec::Auto);
        assert!(candidates(Codec::H264).iter().any(|e| is_hardware(e)));
        assert!(candidates(Codec::H264).contains(&"libopenh264"));
    }

    #[test]
    fn timestamped_names() {
        // 2026-12-01 20:15:30 UTC.
        assert_eq!(timestamped_name("live", Codec::H264, 1_796_156_130), "live-20261201-201530Z.mp4");
        assert_eq!(timestamped_name("", Codec::Png, 0), "projekt-19700101-000000Z");
        assert_eq!(timestamped_name("a", Codec::Vp9, 951_782_400), "a-20000229-000000Z.webm");
    }

    #[test]
    fn png_sequence_writes_frames_and_wav() {
        let folder = std::env::temp_dir().join(format!("projekt-png-seq-{}", std::process::id()));
        let settings = EncodeSettings { path: folder.clone(), codec: Codec::Png, width: 2, height: 1, fps: 30, bitrate_mbps: 0.0, audio: true, fragmented: false };
        let r = Recorder::start(settings);
        r.video(vec![255; 8], 0).unwrap();
        r.video(vec![0; 8], 1).unwrap();
        r.audio(vec![0.5; 96]);
        let s = r.finish();
        assert_eq!((s.frames, s.error.clone(), s.encoder.as_deref()), (2, None, Some("png")), "{s:?}");
        assert!(folder.join("frame_000001.png").exists());
        assert_eq!(std::fs::read(folder.join("audio.wav")).unwrap().len(), 44 + 96 * 2);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
