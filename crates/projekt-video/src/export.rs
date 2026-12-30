//! Video file writing: live recording (`output.file`) and offline export (docs/export-video.md).
//!
//! - [`Codec`]: what the user asks for (H.264, HEVC, AV1, VP9, ProRes, PNG sequence). Each codec
//!   has a list of ffmpeg encoders tried in order, hardware first (NVENC, QSV, AMF, VAAPI), then
//!   the free software encoders of the LGPL build ([`candidates`]).
//! - [`open_sink`]: opens the destination, a [`Sink`] that takes RGBA8 frames and stereo
//!   samples. PNG sequences need no ffmpeg; the other codecs need the `ffmpeg` feature.
//! - [`Recorder`]: a sink on a dedicated thread. The render thread hands it frames without ever
//!   waiting ([`Recorder::try_video`]); the offline export waits instead ([`Recorder::video`]).
//! - [`StagedOutput`]: an offline export is written beside its destination, and takes its place
//!   only once complete. A live recording ([`Recorder::start_live`]) writes straight to a new
//!   file of its own; only a fragmented MP4 or MOV (see [`EncodeSettings::fragmented`]) is
//!   guaranteed readable after a crash, the other containers are not.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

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
    /// Fragmented MP4 / MOV / M4V (live recording): the file stays readable if Projekt stops before
    /// closing it. Other containers are written as usual, with no such guarantee.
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

/// True for the name of a file a PNG sequence writes: `frame_<digits>.png` or `audio.wav`.
fn is_take_file(name: &str) -> bool {
    name == "audio.wav"
        || name.strip_prefix("frame_").and_then(|rest| rest.strip_suffix(".png")).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Folder a PNG sequence asked for at `path` is written to. An existing take is never mixed with
/// the new one: unless `replace` is set, a folder that already holds a take is left alone and the
/// new one goes to the first free `<folder>-2`, `<folder>-3`...
pub fn png_destination(path: &Path, replace: bool) -> PathBuf {
    let folder = png_folder(path);
    let has_take = |f: &Path| std::fs::read_dir(f).is_ok_and(|d| d.flatten().any(|e| is_take_file(&e.file_name().to_string_lossy())));
    if replace || !has_take(&folder) {
        return folder;
    }
    // `.` or `..` has no name to number.
    let named = if folder.file_name().is_some() { folder } else { folder.canonicalize().unwrap_or(folder) };
    (2u32..).map(|n| numbered(&named, "", n)).find(|p| p.symlink_metadata().is_err()).unwrap_or(named)
}

/// `path` with `-<n>` at the end of its name, before the extension `extension` ("" for none).
fn numbered(path: &Path, extension: &str, n: u32) -> PathBuf {
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let suffix = if extension.is_empty() { String::new() } else { format!(".{extension}") };
    let base = name.strip_suffix(&suffix).unwrap_or(&name);
    path.with_file_name(format!("{base}-{n}{suffix}"))
}

fn create_parent(path: &Path) -> std::io::Result<()> {
    path.parent().filter(|p| !p.as_os_str().is_empty()).map_or(Ok(()), std::fs::create_dir_all)
}

/// Creates `path`, which must not exist: a folder for a PNG sequence, else an empty file.
/// Where a symbolic link leads, through every link of the chain, even when the file at the end
/// does not exist yet (a dangling link): the export then creates that file, and the link stays.
/// A path that is not a link is returned as is.
fn resolve_link(path: &Path) -> PathBuf {
    if !path.is_symlink() {
        return path.to_path_buf();
    }
    let mut current = path.to_path_buf();
    for _ in 0..40 {
        let Ok(target) = std::fs::read_link(&current) else { break };
        current = if target.is_absolute() { target } else { current.parent().unwrap_or(Path::new(".")).join(target) };
    }
    current.canonicalize().unwrap_or(current)
}

fn create_exclusive(path: &Path, codec: Codec) -> std::io::Result<()> {
    if codec == Codec::Png { std::fs::create_dir(path) } else { std::fs::File::create_new(path).map(drop) }
}

/// `std::fs::rename`, which replaces an existing file. Windows refuses it while another program
/// (antivirus, indexer, player) holds one of the files: tried again for two seconds.
fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut retries = if cfg!(windows) { 20 } else { 0 };
    loop {
        match std::fs::rename(from, to) {
            // 32: ERROR_SHARING_VIOLATION.
            Err(e) if retries > 0 && (e.kind() == ErrorKind::PermissionDenied || e.raw_os_error() == Some(32)) => {
                retries -= 1;
                std::thread::sleep(Duration::from_millis(100));
            }
            result => return result,
        }
    }
}

/// Moves the file `from` to `to`, which must not exist (reserved first: a file that appears
/// meanwhile is never replaced).
fn move_new(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::File::create_new(to)?;
    rename(from, to).inspect_err(|_| {
        let _ = std::fs::remove_file(to);
    })
}

/// Output of an offline export, written to a temporary place beside its destination (same disk,
/// same extension). Nothing that existed before is touched until [`StagedOutput::publish`];
/// dropped before, it removes its temporary place and nothing else.
pub struct StagedOutput {
    codec: Codec,
    /// Destination asked for (the folder, for a PNG sequence).
    destination: PathBuf,
    replace: bool,
    /// Temporary file or folder, created by this value.
    temporary: PathBuf,
    /// True once `temporary` must stay: published, or the only copy of the result.
    keep: bool,
}

/// What [`StagedOutput::publish`] did.
#[derive(Clone, Debug, PartialEq)]
pub struct Published {
    /// Video file, or folder of the PNG sequence.
    pub path: PathBuf,
    /// Files of an older take still in the folder beside the new PNG sequence.
    pub leftovers: usize,
}

impl StagedOutput {
    /// Prepares the temporary place of an export to `path`. `replace`: the user accepted that
    /// existing files are replaced. Without it, an existing video is an error and a folder that
    /// holds a take is left alone (see [`png_destination`]).
    pub fn create(path: &Path, codec: Codec, replace: bool) -> Result<Self, VideoError> {
        let png = codec == Codec::Png;
        let mut destination = if png { png_folder(path) } else { path.to_path_buf() };
        // The file a link points to is replaced, not the link.
        if !png {
            destination = resolve_link(&destination);
        }
        let target = if png { png_destination(&destination, replace) } else { destination.clone() };
        if let Ok(m) = target.metadata() {
            let refused = match (png, m.is_dir()) {
                (true, false) => Some(ErrorKind::NotADirectory),
                (false, true) => Some(ErrorKind::IsADirectory),
                (false, false) if !replace => Some(ErrorKind::AlreadyExists),
                (false, false) if m.permissions().readonly() => Some(ErrorKind::PermissionDenied),
                _ => None,
            };
            if let Some(kind) = refused {
                return Err(io_error(&target, Error::from(kind)));
            }
        }
        create_parent(&target).map_err(|e| io_error(&target, e))?;
        let extension = target.extension().filter(|_| !png).map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        let name = if png { target.file_name() } else { target.file_stem() }.unwrap_or_default().to_string_lossy().chars().take(60).collect::<String>();
        let mut n = 0u32;
        let temporary = loop {
            let file = format!("{name}.partial-{}-{n}{extension}", std::process::id());
            // In an existing folder, whose parent may be another disk or read-only; else beside it.
            let candidate = if png && target.is_dir() { target.join(file) } else { target.with_file_name(file) };
            match create_exclusive(&candidate, codec) {
                Ok(()) => break candidate,
                Err(e) if e.kind() == ErrorKind::AlreadyExists => n += 1,
                Err(e) => return Err(io_error(&candidate, e)),
            }
        };
        Ok(Self { codec, destination, replace, temporary, keep: false })
    }

    /// Path to give to [`EncodeSettings::path`].
    pub fn path(&self) -> &Path {
        &self.temporary
    }

    /// Puts the finished output (its [`Recorder`] is closed) at its destination. On failure, the
    /// existing files are as before, the result stays in its temporary place and the error gives
    /// its path.
    pub fn publish(mut self) -> Result<Published, VideoError> {
        self.keep = true;
        let target = if self.codec == Codec::Png { png_destination(&self.destination, self.replace) } else { self.destination.clone() };
        let moved = if self.codec == Codec::Png { self.publish_folder(&target) } else { self.publish_file(&target).map(|()| 0) };
        match moved {
            Ok(leftovers) => Ok(Published { path: target, leftovers }),
            Err(e) => Err(VideoError::Ffmpeg(projekt_i18n::t!(
                "export.error.publish",
                path = target.display(),
                error = e,
                kept = self.temporary.display()
            ))),
        }
    }

    fn publish_file(&self, target: &Path) -> std::io::Result<()> {
        // On the disk before it replaces the old file, for a power cut in between.
        std::fs::OpenOptions::new().write(true).open(&self.temporary)?.sync_all()?;
        if self.replace { rename(&self.temporary, target) } else { move_new(&self.temporary, target) }
    }

    /// Returns the number of files of an older take left in the folder.
    fn publish_folder(&self, target: &Path) -> std::io::Result<usize> {
        if target.symlink_metadata().is_err() {
            return rename(&self.temporary, target).map(|()| 0);
        }
        let names = |folder: &Path| -> std::io::Result<BTreeSet<OsString>> {
            let mut names = BTreeSet::new();
            for entry in std::fs::read_dir(folder)? {
                let name = entry?.file_name();
                if is_take_file(&name.to_string_lossy()) {
                    names.insert(name);
                }
            }
            Ok(names)
        };
        let new = names(&self.temporary)?;
        // The replaced files wait here: a failure puts them back.
        let replaced = self.temporary.join("replaced");
        std::fs::create_dir(&replaced)?;
        let mut done: Vec<(&OsString, bool)> = Vec::new();
        let mut result = Ok(());
        for name in &new {
            let (from, to) = (self.temporary.join(name), target.join(name));
            let old = match to.symlink_metadata() {
                Ok(m) if m.is_dir() => {
                    result = Err(Error::from(ErrorKind::IsADirectory));
                    break;
                }
                Ok(_) => self.replace,
                Err(_) => false,
            };
            if old && let Err(e) = rename(&to, &replaced.join(name)) {
                result = Err(e);
                break;
            }
            if let Err(e) = move_new(&from, &to) {
                if old {
                    let _ = rename(&replaced.join(name), &to);
                }
                result = Err(e);
                break;
            }
            done.push((name, old));
        }
        if let Err(e) = result {
            for (name, old) in done.into_iter().rev() {
                let to = target.join(name);
                if rename(&to, &self.temporary.join(name)).is_ok() && old {
                    let _ = rename(&replaced.join(name), &to);
                }
            }
            // Only when empty: a file that could not be put back stays there.
            let _ = std::fs::remove_dir(&replaced);
            return Err(e);
        }
        let leftovers = names(target).map_or(0, |all| all.difference(&new).count());
        let _ = std::fs::remove_dir_all(&self.temporary);
        Ok(leftovers)
    }
}

impl Drop for StagedOutput {
    fn drop(&mut self) {
        if !self.keep {
            let _ = if self.codec == Codec::Png { std::fs::remove_dir_all(&self.temporary) } else { std::fs::remove_file(&self.temporary) };
        }
    }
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
    /// True once the file is closed: `error` then tells whether it is complete.
    pub finished: bool,
    /// File or folder being written, once its name is settled.
    pub path: Option<PathBuf>,
}

struct Shared {
    status: Mutex<RecorderStatus>,
    /// Video frames handed over and not written yet.
    pending: AtomicUsize,
    frames: AtomicU64,
}

impl Shared {
    fn status(&self) -> MutexGuard<'_, RecorderStatus> {
        self.status.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Records an error; the first one is kept.
    fn fail(&self, e: String) {
        self.status().error.get_or_insert(e);
    }
}

/// Marks the recorder finished when its thread ends, a panic included: nobody waits for a thread
/// that is gone.
struct Closing<'a>(&'a Shared);

impl Drop for Closing<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            self.0.fail(projekt_i18n::t!("export.error.stopped"));
        }
        self.0.status().finished = true;
    }
}

/// A live recording, as [`finish_live`] sees it.
struct Live {
    tx: Sender<Message>,
    shared: Arc<Shared>,
    /// Name asked for: the only one known until the file is reserved.
    wished: PathBuf,
}

/// Live recordings not known to be closed, for [`finish_live`].
static LIVE: Mutex<Vec<Live>> = Mutex::new(Vec::new());

/// Closes every live recording ([`Recorder::start_live`]) and waits until their files are written,
/// for `timeout` at most. Called when the application closes: dropping a [`Recorder`] does not
/// wait, since a node can be deleted while the render runs. Returns the recordings still being
/// written when the time ran out (none in the normal case): their files may be incomplete.
#[must_use]
pub fn finish_live(timeout: Duration) -> Vec<PathBuf> {
    let live = std::mem::take(&mut *LIVE.lock().unwrap_or_else(|p| p.into_inner()));
    for l in &live {
        let _ = l.tx.send(Message::Finish);
    }
    let deadline = Instant::now() + timeout;
    loop {
        let unfinished: Vec<PathBuf> = live
            .iter()
            .filter_map(|l| {
                let status = l.shared.status();
                (!status.finished).then(|| status.path.clone().unwrap_or_else(|| l.wished.clone()))
            })
            .collect();
        if unfinished.is_empty() || Instant::now() >= deadline {
            return unfinished;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Live recordings whose owner went away while they were writing (see [`abandon`]).
static ABANDONED: Mutex<Vec<Recorder>> = Mutex::new(Vec::new());
/// Failures that their owner could not report any more (see [`keep_failure`]).
static ABANDONED_FAILURES: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Closes a live recording whose owner goes away while it writes (a node deleted, a project
/// replaced): the file is still finalized, its failure is kept for [`take_abandoned_failures`],
/// and [`finish_live`] waits for it like any other live recording.
pub fn abandon(mut recorder: Recorder) {
    recorder.stop();
    ABANDONED.lock().unwrap_or_else(|p| p.into_inner()).push(recorder);
}

/// Keeps a failure that its owner can no longer report, for [`take_abandoned_failures`].
pub fn keep_failure(message: String) {
    ABANDONED_FAILURES.lock().unwrap_or_else(|p| p.into_inner()).push(message);
}

/// Failures to report, each once: those kept, and those of the abandoned recordings that have
/// finished with an error. Read without waiting: the application calls it at each frame, and an
/// abandoned recording that is still being written stays for the next call.
pub fn take_abandoned_failures() -> Vec<String> {
    let mut failures = std::mem::take(&mut *ABANDONED_FAILURES.lock().unwrap_or_else(|p| p.into_inner()));
    ABANDONED.lock().unwrap_or_else(|p| p.into_inner()).retain(|recorder| {
        let status = recorder.status();
        if !status.finished {
            return true;
        }
        if let Some(error) = status.error {
            let path = status.path.as_deref().map_or_else(|| "...".into(), |p| p.display().to_string());
            failures.push(projekt_i18n::t!("node.output.file.error.not_saved", path = path, error = error));
        }
        false
    });
    failures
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
        Self::spawn(settings, false)
    }

    /// Same, for a live recording: `settings.path` is the wished name. The thread reserves a file
    /// of its own (`name-2`, `name-3`... when it is taken): [`RecorderStatus::path`]. See also
    /// [`finish_live`].
    pub fn start_live(settings: EncodeSettings) -> Self {
        let wished = settings.path.clone();
        let recorder = Self::spawn(settings, true);
        let mut live = LIVE.lock().unwrap_or_else(|p| p.into_inner());
        live.retain(|l| !l.shared.status().finished);
        live.push(Live { tx: recorder.tx.clone(), shared: recorder.shared.clone(), wished });
        recorder
    }

    fn spawn(settings: EncodeSettings, live: bool) -> Self {
        let shared = Arc::new(Shared {
            status: Mutex::new(RecorderStatus::default()),
            pending: AtomicUsize::new(0),
            frames: AtomicU64::new(0),
        });
        let (tx, rx) = mpsc::channel();
        let s = shared.clone();
        let thread = std::thread::Builder::new().name("projekt-recorder".into()).spawn(move || run(settings, live, rx, &s));
        let thread = match thread {
            Ok(t) => Some(t),
            Err(e) => {
                shared.fail(e.to_string());
                shared.status().finished = true;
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
        self.shared.status().error.is_some()
    }

    pub fn status(&self) -> RecorderStatus {
        let mut s = self.shared.status().clone();
        s.frames = self.shared.frames.load(Ordering::Acquire);
        s
    }

    /// Asks the thread to close the file, without waiting (the live recording stops): the file is
    /// complete once [`RecorderStatus::finished`] is true without error.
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

/// Reserves the file (the folder, for a PNG sequence) of a live recording that wishes to be named
/// `path`: created here, so that no other recording can take it.
fn reserve(path: &Path, codec: Codec) -> Result<PathBuf, VideoError> {
    create_parent(path).map_err(|e| io_error(path, e))?;
    let mut n = 1;
    loop {
        let candidate = if n == 1 { path.to_path_buf() } else { numbered(path, codec.extension(), n) };
        match create_exclusive(&candidate, codec) {
            Ok(()) => return Ok(candidate),
            Err(_) if candidate.symlink_metadata().is_ok() => n += 1,
            Err(e) => return Err(io_error(&candidate, e)),
        }
    }
}

fn run(mut settings: EncodeSettings, live: bool, rx: Receiver<Message>, shared: &Shared) {
    // Declared first: the recorder is finished after the sink is closed.
    let _closing = Closing(shared);
    let opened = if live { reserve(&settings.path, settings.codec).map(|p| settings.path = p) } else { Ok(()) };
    let reserved = live && opened.is_ok();
    let opened = opened.and_then(|()| {
        shared.status().path = Some(settings.path.clone());
        open_sink(&settings)
    });
    let mut sink = match opened {
        Ok(s) => {
            shared.status().encoder = Some(s.encoder());
            Some(s)
        }
        Err(e) => {
            shared.fail(e.to_string());
            None
        }
    };
    // After an error, the messages are still taken until the end, so that no sender waits.
    let mut broken = sink.is_none();
    for m in rx.iter() {
        let written = match (m, sink.as_mut().filter(|_| !broken)) {
            (Message::Finish, _) => break,
            (Message::Video(data, pts), sink) => {
                let written = sink.map_or(Ok(()), |s| {
                    s.video(&data, pts).map(|()| {
                        shared.frames.fetch_add(1, Ordering::AcqRel);
                    })
                });
                shared.pending.fetch_sub(1, Ordering::AcqRel);
                written
            }
            (Message::Audio(samples), sink) => sink.map_or(Ok(()), |s| s.audio(&samples)),
        };
        if let Err(e) = written {
            broken = true;
            shared.fail(e.to_string());
        }
    }
    if let Some(mut s) = sink.take()
        && let Err(e) = s.finish()
    {
        shared.fail(e.to_string());
    }
    // A recording that wrote nothing leaves no empty file behind.
    if reserved && shared.status().error.is_some() {
        if settings.codec == Codec::Png {
            // Refused when the folder holds something.
            let _ = std::fs::remove_dir(&settings.path);
        } else if settings.path.metadata().is_ok_and(|m| m.len() == 0) {
            let _ = std::fs::remove_file(&settings.path);
        }
    }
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

    /// Fresh folder of a test.
    fn test_folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("projekt-export-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn png_settings(path: PathBuf, audio: bool) -> EncodeSettings {
        EncodeSettings { path, codec: Codec::Png, width: 2, height: 1, fps: 30, bitrate_mbps: 0.0, audio, fragmented: false }
    }

    /// `f` on its own thread, for at most 20 s: a blocked writer fails the test, not the run.
    fn within_deadline<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || tx.send(f()));
        rx.recv_timeout(std::time::Duration::from_secs(20)).expect("the writer is blocked")
    }

    /// A PNG sequence asked for under a plain file: the destination cannot open.
    #[test]
    fn a_sink_that_does_not_open_returns_its_error_without_blocking() {
        let folder = test_folder("blocked");
        let plain = folder.join("plain");
        std::fs::write(&plain, b"text").unwrap();
        let settings = png_settings(plain.join("frames"), true);
        let status = within_deadline(move || {
            let r = Recorder::start(settings);
            // More frames than the queue holds: handing them over must not block either.
            for k in 0..20 {
                let _ = r.video(vec![0; 8], k);
                r.audio(vec![0.0; 8]);
            }
            r.finish()
        });
        assert!(status.finished);
        assert_eq!((status.frames, status.encoder), (0, None));
        assert!(status.error.as_deref().is_some_and(|e| e.contains("plain")), "{:?}", status.error);
        assert_eq!(std::fs::read(&plain).unwrap(), b"text");
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// Every file of `folder`, with its content.
    fn contents(folder: &Path) -> Vec<(OsString, Vec<u8>)> {
        let mut files: Vec<_> = std::fs::read_dir(folder).unwrap().flatten().map(|e| (e.file_name(), std::fs::read(e.path()).unwrap_or_default())).collect();
        files.sort();
        files
    }

    /// Folder that holds an old, longer take with its sound.
    fn old_take(name: &str) -> PathBuf {
        let folder = test_folder(name);
        for (file, data) in [("frame_000000.png", "old 0"), ("frame_999999.png", "old 999999"), ("audio.wav", "old sound"), ("notes.txt", "notes")] {
            std::fs::write(folder.join(file), data).unwrap();
        }
        folder
    }

    /// Writes `frames` frames and the sound to `staged`.
    fn write_take(staged: &StagedOutput, frames: i64) -> RecorderStatus {
        let r = Recorder::start(png_settings(staged.path().to_path_buf(), true));
        for k in 0..frames {
            let _ = r.video(vec![255; 8], k);
        }
        r.audio(vec![0.5; 96]);
        r.finish()
    }

    #[test]
    fn an_unpublished_sequence_changes_nothing() {
        let folder = old_take("unpublished");
        let before = contents(&folder);
        // Cancelled.
        let staged = StagedOutput::create(&folder, Codec::Png, true).unwrap();
        assert_eq!(write_take(&staged, 2).error, None);
        drop(staged);
        assert_eq!(contents(&folder), before);
        // Failed: a folder stands where the second frame goes.
        let staged = StagedOutput::create(&folder, Codec::Png, true).unwrap();
        std::fs::create_dir(staged.path().join("frame_000001.png")).unwrap();
        let status = write_take(&staged, 3);
        assert!(status.error.is_some_and(|e| e.contains("frame_000001.png")));
        assert_eq!(status.frames, 1);
        drop(staged);
        assert_eq!(contents(&folder), before);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_new_take_is_not_mixed_with_an_old_one() {
        let root = test_folder("takes");
        let folder = root.join("take");
        for expected in ["take", "take-2", "take-3"] {
            let staged = StagedOutput::create(&folder, Codec::Png, false).unwrap();
            write_take(&staged, 2);
            assert_eq!(staged.publish().unwrap(), Published { path: root.join(expected), leftovers: 0 });
            assert_eq!(contents(&root.join(expected)).len(), 3);
        }
        assert_eq!(contents(&root).len(), 3, "no temporary folder left");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_accepted_replacement_reports_what_remains_of_the_old_take() {
        let folder = old_take("accepted");
        let staged = StagedOutput::create(&folder, Codec::Png, true).unwrap();
        write_take(&staged, 2);
        assert_eq!(staged.publish().unwrap(), Published { path: folder.clone(), leftovers: 1 });
        let names: Vec<_> = contents(&folder).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["audio.wav", "frame_000000.png", "frame_000001.png", "frame_999999.png", "notes.txt"]);
        assert_ne!(std::fs::read(folder.join("frame_000000.png")).unwrap(), b"old 0");
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// The third file cannot be put in place: the first two are taken back, the old ones return.
    #[test]
    fn a_failed_publication_restores_the_old_files_and_keeps_the_result() {
        let folder = old_take("publication");
        std::fs::create_dir(folder.join("frame_000001.png")).unwrap();
        let before = contents(&folder);
        let staged = StagedOutput::create(&folder, Codec::Png, true).unwrap();
        write_take(&staged, 2);
        let temporary = staged.path().to_path_buf();
        let error = staged.publish().unwrap_err().to_string();
        assert!(error.contains(&temporary.display().to_string()), "{error}");
        let names: Vec<_> = contents(&temporary).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["audio.wav", "frame_000000.png", "frame_000001.png"]);
        std::fs::remove_dir_all(&temporary).unwrap();
        assert_eq!(contents(&folder), before);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A video file, whatever writes it: the staging does not depend on ffmpeg.
    #[test]
    fn a_video_file_is_replaced_only_when_accepted_and_complete() {
        let folder = test_folder("staged-video");
        let path = folder.join("old.mp4");
        std::fs::write(&path, b"old").unwrap();
        assert!(StagedOutput::create(&path, Codec::H264, false).is_err());
        assert!(StagedOutput::create(&folder, Codec::H264, true).is_err(), "a folder is not a video file");
        let staged = StagedOutput::create(&path, Codec::H264, true).unwrap();
        assert_eq!(staged.path().extension(), path.extension());
        std::fs::write(staged.path(), b"partial").unwrap();
        drop(staged);
        assert_eq!(contents(&folder), [("old.mp4".into(), b"old".to_vec())]);
        let staged = StagedOutput::create(&path, Codec::H264, true).unwrap();
        std::fs::write(staged.path(), b"new").unwrap();
        staged.publish().unwrap();
        assert_eq!(contents(&folder), [("old.mp4".into(), b"new".to_vec())]);

        // A file that appears during an export that was not to replace anything.
        let path = folder.join("late.mp4");
        let staged = StagedOutput::create(&path, Codec::H264, false).unwrap();
        std::fs::write(staged.path(), b"result").unwrap();
        std::fs::write(&path, b"someone else").unwrap();
        let temporary = staged.path().to_path_buf();
        assert!(staged.publish().unwrap_err().to_string().contains(&temporary.display().to_string()));
        assert_eq!(std::fs::read(&path).unwrap(), b"someone else");
        assert_eq!(std::fs::read(&temporary).unwrap(), b"result");
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A link whose target does not exist yet is followed: the export goes to the file it points
    /// to, and the link itself stays.
    #[cfg(unix)]
    #[test]
    fn an_export_to_a_dangling_link_writes_the_file_it_points_to() {
        let d = std::env::temp_dir().join(format!("projekt-dangling-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let target = d.join("real.mp4");
        let link = d.join("link.mp4");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let staged = StagedOutput::create(&link, Codec::H264, true).unwrap();
        assert_eq!(staged.destination, target, "the file behind the link, not the link");
        assert!(link.is_symlink(), "the link is not replaced");
        drop(staged);
        let _ = std::fs::remove_dir_all(d);
    }

    /// One test for the live recordings: `finish_live` closes those of the whole process.
    #[test]
    fn live_recordings_get_their_own_folder_and_are_closed_at_exit() {
        let folder = test_folder("live");
        let path = folder.join("live-20261201-201530Z");
        let recorders = [0, 1].map(|_| Recorder::start_live(png_settings(path.clone(), true)));
        for (n, r) in recorders.iter().enumerate() {
            for k in 0..=n as i64 {
                r.video(vec![0; 8], k).unwrap();
            }
        }
        // As when the application closes: nobody stopped them.
        assert!(finish_live(Duration::from_secs(20)).is_empty());
        let mut paths = Vec::new();
        for (n, r) in recorders.iter().enumerate() {
            let status = r.status();
            assert_eq!((status.finished, status.error, status.frames), (true, None, n as u64 + 1));
            let path = status.path.unwrap();
            assert_eq!(contents(&path).len(), n + 2, "frames and audio.wav");
            paths.push(path);
        }
        paths.sort();
        assert_eq!(paths, [path, folder.join("live-20261201-201530Z-2")]);

        // The wait is bounded: a recording that never ends does not hold the application, and it is
        // named, by its settled path if it has one. One that is closed is not.
        let stuck = |finished: bool, path: Option<PathBuf>, wished: &str| {
            let status = Mutex::new(RecorderStatus { finished, path, ..Default::default() });
            let shared = Shared { status, pending: AtomicUsize::new(0), frames: AtomicU64::new(0) };
            LIVE.lock().unwrap().push(Live { tx: mpsc::channel().0, shared: Arc::new(shared), wished: wished.into() });
        };
        stuck(false, Some("a-2.mp4".into()), "a.mp4");
        stuck(true, None, "closed.mp4");
        stuck(false, None, "b.mp4");
        let start = Instant::now();
        assert_eq!(finish_live(Duration::from_millis(50)), [PathBuf::from("a-2.mp4"), PathBuf::from("b.mp4")]);
        assert!(start.elapsed() >= Duration::from_millis(50));
        assert!(start.elapsed() < Duration::from_secs(10));
        let _ = std::fs::remove_dir_all(&folder);
    }
}
