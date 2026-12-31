//! Depth of a video or a picture, computed offline by [`projekt_engine::depth_model`]:
//! `projekt --depth <input> --output <output>`, and the thread behind `crate::depth_window`.
//!
//! A video is read once. Each frame is turned upright, reduced and given to the model, while the
//! next one is decoded. The raw values go to a scratch file (it removes itself, even if the program
//! is killed), because their range is only known at the end: the video is normalized **as a
//! whole**, a frame alone would make the depth pump. The second pass writes the result with the
//! timestamps and the length of the source, so that both videos stay together, loops included.
//!
//! The result is written beside its destination and renamed once complete ([`StagedOutput`]): a
//! cancellation or an error leaves an existing file as it was.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use projekt_engine::depth_model::{
    Accelerator, DEFAULT_SHORT_SIDE, DepthEvent, DepthFiles, DepthRange, DepthWorker, LoadError, Loader, PATCH, Picture, input_size, to_gray16,
};
use projekt_i18n::t;
use projekt_video::export::{Codec, StagedOutput};

use crate::depth_files::{self, Store};

/// Shorter sides accepted on the command line.
const SIDES: std::ops::RangeInclusive<u32> = 126..=1036;
/// Largest weight of the past in the smoothing.
pub const MAX_SMOOTHING: f32 = 0.9;
/// Longest wait for the model to stop, after a cancellation.
const CLOSE: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq)]
pub struct DepthJob {
    pub input: PathBuf,
    /// `.mov` for a video; `.exr` or `.png` for a picture.
    pub output: PathBuf,
    /// Shorter side of the picture given to the model.
    pub short_side: u32,
    /// Weight of the past in each frame, 0 (off) to [`MAX_SMOOTHING`].
    pub smoothing: f32,
    /// Near white and far black, instead of the convention of the other depth nodes.
    pub near_white: bool,
    /// The user accepted that an existing file is replaced.
    pub replace: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    /// Checking the files and opening the model.
    #[default]
    Opening,
    Estimating,
    Writing,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    pub stage: Stage,
    pub frame: u64,
    /// Estimated from the length and the rate: a video may hold a few frames more or less.
    pub total: u64,
    /// Seconds left in this stage.
    pub remaining: Option<f64>,
    /// What the model really runs on, once known.
    pub accelerator: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DepthReport {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub frames: u64,
    /// Seconds; 0 for a picture.
    pub duration: f64,
    pub accelerator: String,
    /// Average time of the model, in milliseconds.
    pub inference: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    Cancelled,
    /// The graphics card cannot be used: the processor may be offered.
    Gpu(String),
    Other(String),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Cancelled => f.write_str(&t!("depth.error.cancelled")),
            Failure::Gpu(e) | Failure::Other(e) => f.write_str(e),
        }
    }
}

impl From<String> for Failure {
    fn from(e: String) -> Self {
        Failure::Other(e)
    }
}

/// Gives the opening of the model for an input size.
pub type Opening<'a> = &'a dyn Fn((u32, u32)) -> Loader;
type OnProgress<'a> = &'a mut dyn FnMut(Progress);

/// True for a picture, false for a video (from the extension, like the nodes).
pub fn is_picture(path: &Path) -> bool {
    image::ImageFormat::from_path(path).is_ok_and(|f| f.reading_enabled())
}

/// Default destination, beside `input`.
pub fn default_output(input: &Path) -> PathBuf {
    let stem = input.file_stem().unwrap_or_default().to_string_lossy();
    input.with_file_name(format!("{stem}_depth.{}", if is_picture(input) { "exr" } else { "mov" }))
}

fn same_file(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// What is wrong with the destination, before anything is computed.
pub fn check_output(job: &DepthJob) -> Result<(), String> {
    let accepted: &[&str] = if is_picture(&job.input) { &["exr", "png"] } else { &["mov"] };
    let extension = job.output.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    if !accepted.contains(&extension.as_str()) {
        return Err(t!("depth.error.extension", accepted = accepted.iter().map(|e| format!(".{e}")).collect::<Vec<_>>().join(", ")));
    }
    if same_file(&job.input, &job.output) {
        return Err(t!("depth.error.same_file"));
    }
    if !job.replace && job.output.exists() {
        return Err(t!("depth.error.exists", path = job.output.display()));
    }
    Ok(())
}

/// Computes `job` with the real model. The files are checked first, on the thread of the model.
pub fn run(job: &DepthJob, store: &Store, accelerator: Accelerator, cancel: &AtomicBool, progress: OnProgress<'_>) -> Result<DepthReport, Failure> {
    let opening = |size: (u32, u32)| -> Loader {
        let store = store.clone();
        Box::new(move || {
            let files: DepthFiles = store.files().map_err(LoadError::Other)?;
            projekt_engine::depth_model::load(&files, accelerator, size)
        })
    };
    run_with(job, &opening, cancel, progress)
}

/// [`run`] with any model.
pub fn run_with(job: &DepthJob, opening: Opening<'_>, cancel: &AtomicBool, progress: OnProgress<'_>) -> Result<DepthReport, Failure> {
    check_output(job)?;
    if !job.input.is_file() {
        return Err(t!("depth.error.input", path = job.input.display()).into());
    }
    if is_picture(&job.input) { picture(job, opening, cancel, progress) } else { video(job, opening, cancel, progress) }
}

/// Tells the engine where the model of the `texture.depth_estimate` nodes is: the installed files,
/// checked on the thread of the model. Nothing is ever downloaded from here.
pub fn register_provider() {
    projekt_engine::depth_model::set_provider(Arc::new(|accelerator, size| -> Loader {
        Box::new(move || {
            let files = installed(Store::open())?;
            projekt_engine::depth_model::load(&files, accelerator, size)
        })
    }));
}

/// The files of the store, or the message that says how to install them.
fn installed(store: Result<Store, String>) -> Result<DepthFiles, LoadError> {
    let store = store.map_err(LoadError::Other)?;
    store.files().map_err(|e| LoadError::Missing(t!("node.texture.depth_estimate.error.missing", detail = e)))
}

/// The open model and what the user is told about it.
struct Estimator {
    worker: DepthWorker,
    size: (u32, u32),
    accelerator: String,
    inference: Duration,
    count: u64,
}

impl Estimator {
    fn open(opening: Opening<'_>, size: (u32, u32), cancel: &AtomicBool) -> Result<Self, Failure> {
        let worker = DepthWorker::with_loader(opening(size))?;
        match worker.wait(cancel) {
            Some(DepthEvent::Ready(accelerator)) => Ok(Self { worker, size, accelerator, inference: Duration::ZERO, count: 0 }),
            Some(DepthEvent::Failed(e @ LoadError::Gpu(_))) => Err(Failure::Gpu(e.to_string())),
            Some(DepthEvent::Failed(e)) => Err(Failure::Other(e.to_string())),
            _ => {
                worker.close(CLOSE);
                Err(Failure::Cancelled)
            }
        }
    }

    fn estimate(&mut self, id: u64, picture: Picture, cancel: &AtomicBool) -> Result<Vec<f32>, Failure> {
        // Refused when the worker is busy or gone: nothing would come back, and the wait would not end.
        if !self.worker.submit(id, picture) {
            return Err(Failure::Other(t!("depth.error.refused")));
        }
        match self.worker.wait(cancel) {
            Some(DepthEvent::Depth { values, inference, .. }) => {
                self.inference += inference;
                self.count += 1;
                let values = values?;
                if values.len() != self.size.0 as usize * self.size.1 as usize {
                    return Err(Failure::Other(t!("engine.depth.error.inference", error = values.len())));
                }
                Ok(values)
            }
            None if cancel.load(Ordering::Relaxed) => Err(Failure::Cancelled),
            _ => Err(Failure::Other(t!("export.error.stopped"))),
        }
    }

    fn average(&self) -> f64 {
        self.inference.as_secs_f64() * 1000.0 / self.count.max(1) as f64
    }
}

/// `image`, reduced to the input size of the model.
fn reduce(image: &image::RgbImage, (width, height): (u32, u32)) -> Picture {
    use image::imageops::{FilterType, resize, thumbnail};
    // Averaging first makes the filter below affordable on a 4K frame.
    let half;
    let image = if image.width() >= width * 4 && image.height() >= height * 4 {
        half = thumbnail(image, width * 2, height * 2);
        &half
    } else {
        image
    };
    let rgb = if image.dimensions() == (width, height) { image.clone() } else { resize(image, width, height, FilterType::CatmullRom) };
    Picture { width, height, rgb: rgb.into_raw() }
}

fn cancelled(cancel: &AtomicBool) -> Result<(), Failure> {
    if cancel.load(Ordering::Relaxed) { Err(Failure::Cancelled) } else { Ok(()) }
}

fn picture(job: &DepthJob, opening: Opening<'_>, cancel: &AtomicBool, progress: OnProgress<'_>) -> Result<DepthReport, Failure> {
    progress(Progress { total: 1, ..Default::default() });
    let read_error = |e: image::ImageError| t!("engine.image.read_failed", path = job.input.display(), e = e);
    let decoded = image::open(&job.input).map_err(read_error)?;
    // A linear picture (EXR, HDR) looks like what the model knows once encoded.
    let decoded = if matches!(decoded, image::DynamicImage::ImageRgb32F(_) | image::DynamicImage::ImageRgba32F(_)) {
        let mut linear = decoded.to_rgb32f();
        linear.iter_mut().for_each(|v| *v = v.clamp(0.0, 1.0).powf(1.0 / 2.2));
        image::DynamicImage::ImageRgb32F(linear).to_rgb8()
    } else {
        decoded.to_rgb8()
    };
    let (width, height) = decoded.dimensions();
    let size = input_size(width, height, job.short_side);
    let staged = StagedOutput::create(&job.output, Codec::ProRes, job.replace).map_err(|e| e.to_string())?;
    let mut model = Estimator::open(opening, size, cancel)?;
    progress(Progress { stage: Stage::Estimating, total: 1, accelerator: model.accelerator.clone(), ..Default::default() });
    let values = model.estimate(0, reduce(&decoded, size), cancel)?;
    let mut range = DepthRange::default();
    range.include(&values);
    let gray = image::ImageBuffer::<image::Luma<u16>, _>::from_raw(size.0, size.1, to_gray16(&values, range, job.near_white)).ok_or_else(|| "size".to_string())?;
    // As large as its source: it covers it exactly.
    let gray = image::imageops::resize(&gray, width, height, image::imageops::FilterType::Triangle);
    cancelled(cancel)?;
    let result = if job.output.extension().is_some_and(|e| e.eq_ignore_ascii_case("exr")) {
        let rgb = image::Rgb32FImage::from_fn(width, height, |x, y| image::Rgb([f32::from(gray.get_pixel(x, y)[0]) / 65_535.0; 3]));
        image::DynamicImage::ImageRgb32F(rgb)
    } else {
        image::DynamicImage::ImageLuma16(gray)
    };
    result.save(staged.path()).map_err(|e| t!("export.error.write", path = job.output.display(), error = e))?;
    cancelled(cancel)?;
    let path = staged.publish().map_err(|e| e.to_string())?.path;
    let report = DepthReport { path, width, height, frames: 1, duration: 0.0, accelerator: model.accelerator.clone(), inference: model.average() };
    model.worker.close(CLOSE);
    Ok(report)
}

#[cfg(not(feature = "video"))]
fn video(_: &DepthJob, _: Opening<'_>, _: &AtomicBool, _: OnProgress<'_>) -> Result<DepthReport, Failure> {
    Err(t!("depth.error.no_video").into())
}

#[cfg(feature = "video")]
use video::video;

#[cfg(feature = "video")]
mod video {
    use std::fs::{File, OpenOptions};
    use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write};
    use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};

    use projekt_engine::depth_model::Smoother;
    use projekt_video::depth::GrayWriter;
    use projekt_video::{DecoderOptions, FrameFormat, VideoDecoder};

    use super::*;

    /// What the decoding thread sends, in order.
    enum Decoded {
        Opened(Source),
        Frame { picture: Picture, seconds: Option<f64> },
        End,
        Failed(String),
    }

    struct Source {
        /// Upright size, pixel ratio applied.
        display: (u32, u32),
        size: (u32, u32),
        time_base: (i32, i32),
        fps: f64,
        duration: f64,
    }

    /// Decodes `input` until the end, or until nobody listens any more.
    fn decode(input: &Path, short_side: u32, output: &SyncSender<Decoded>) -> Result<(), String> {
        let options = DecoderOptions { output: FrameFormat::Rgba, ..Default::default() };
        let mut decoder = VideoDecoder::open(input, options).map_err(|e| e.to_string())?;
        let info = decoder.info().clone();
        let rotation = info.rotation.rem_euclid(360);
        let wide = ((f64::from(info.width) * info.sar).round() as u32).max(1);
        let display = if rotation % 180 == 90 { (info.height, wide) } else { (wide, info.height) };
        let size = input_size(display.0, display.1, short_side);
        // The frames are reduced before they are turned.
        let before = if rotation % 180 == 90 { (size.1, size.0) } else { size };
        let source = Source { display, size, time_base: decoder.time_base(), fps: info.fps, duration: info.duration };
        if output.send(Decoded::Opened(source)).is_err() {
            return Ok(());
        }
        while let Some(frame) = decoder.next_frame().map_err(|e| e.to_string())? {
            let rgb: Vec<u8> = frame.data.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect();
            let image = image::RgbImage::from_raw(frame.width, frame.height, rgb).ok_or_else(|| "size".to_string())?;
            let small = reduce(&image, before);
            let picture = if rotation == 0 {
                small
            } else {
                let small = image::RgbImage::from_raw(small.width, small.height, small.rgb).ok_or_else(|| "size".to_string())?;
                // The rotation of the container is counter-clockwise.
                let turned = match rotation {
                    90 => image::imageops::rotate270(&small),
                    180 => image::imageops::rotate180(&small),
                    270 => image::imageops::rotate90(&small),
                    _ => small,
                };
                Picture { width: turned.width(), height: turned.height(), rgb: turned.into_raw() }
            };
            if output.send(Decoded::Frame { picture, seconds: frame.pts_seconds }).is_err() {
                return Ok(());
            }
        }
        let _ = output.send(Decoded::End);
        Ok(())
    }

    fn next(frames: &Receiver<Decoded>, cancel: &AtomicBool) -> Result<Decoded, Failure> {
        loop {
            cancelled(cancel)?;
            match frames.recv_timeout(Duration::from_millis(50)) {
                Ok(Decoded::Failed(e)) => return Err(Failure::Other(e)),
                Ok(d) => return Ok(d),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(Failure::Other(t!("export.error.stopped"))),
            }
        }
    }

    /// Raw values of every frame, on the disk: 12 bits over the range of the frame (finer than the
    /// 10 bits of the result), differences between neighbours, compressed. The file has no name
    /// any more, or goes when it is closed: nothing is left behind, whatever happens.
    pub(super) struct Scratch {
        file: BufWriter<File>,
        lengths: Vec<(u32, f32, f32)>,
        path: PathBuf,
    }

    const LEVELS: f32 = 4095.0;

    impl Scratch {
        pub(super) fn create(path: PathBuf) -> Result<Self, String> {
            let mut options = OpenOptions::new();
            options.read(true).write(true).create_new(true);
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                const FILE_FLAG_DELETE_ON_CLOSE: u32 = 0x0400_0000;
                options.custom_flags(FILE_FLAG_DELETE_ON_CLOSE);
            }
            let error = |e| t!("cli.error.write", path = path.display(), error = e);
            let file = options.open(&path).map_err(error)?;
            #[cfg(unix)]
            std::fs::remove_file(&path).map_err(error)?;
            Ok(Self { file: BufWriter::new(file), lengths: Vec::new(), path })
        }

        pub(super) fn push(&mut self, values: &[f32]) -> Result<(), String> {
            let mut r = DepthRange::default();
            r.include(values);
            let (min, span) = if r.max > r.min { (r.min, r.max - r.min) } else if r.min.is_finite() { (r.min, 0.0) } else { (0.0, 0.0) };
            let scale = if span > 0.0 { LEVELS / span } else { 0.0 };
            let mut previous = 0u16;
            let (mut low, mut high) = (Vec::with_capacity(values.len() * 2), Vec::with_capacity(values.len()));
            for v in values {
                // Not a number: as far as possible.
                let level = if v.is_finite() { ((v - min) * scale).round() as u16 } else { 0 };
                let [a, b] = level.wrapping_sub(previous).to_le_bytes();
                low.push(a);
                high.push(b);
                previous = level;
            }
            low.append(&mut high);
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
            let written = z.write_all(&low).and_then(|()| z.finish()).and_then(|bytes| {
                self.lengths.push((bytes.len() as u32, min, span));
                self.file.write_all(&bytes)
            });
            written.map_err(|e| t!("cli.error.write", path = self.path.display(), error = e))
        }

        /// Gives every frame back, in order, `size` values each.
        pub(super) fn read(self, size: usize, each: &mut dyn FnMut(usize, &[f32]) -> Result<(), Failure>) -> Result<(), Failure> {
            let error = |e: std::io::Error| t!("cli.error.read", path = self.path.display(), error = e);
            let mut file = self.file.into_inner().map_err(|e| error(e.into_error()))?;
            file.seek(SeekFrom::Start(0)).map_err(error)?;
            let mut file = BufReader::new(file);
            let (mut bytes, mut values) = (Vec::new(), vec![0.0f32; size]);
            for (k, (length, min, span)) in self.lengths.iter().enumerate() {
                bytes.clear();
                flate2::read::ZlibDecoder::new((&mut file).take(u64::from(*length))).read_to_end(&mut bytes).map_err(error)?;
                if bytes.len() != size * 2 {
                    return Err(Failure::Other(error(std::io::ErrorKind::InvalidData.into())));
                }
                let (low, high) = bytes.split_at(size);
                let mut level = 0u16;
                for (v, (a, b)) in values.iter_mut().zip(low.iter().zip(high)) {
                    level = level.wrapping_add(u16::from_le_bytes([*a, *b]));
                    *v = min + f32::from(level) / LEVELS * span;
                }
                each(k, &values)?;
            }
            Ok(())
        }
    }

    /// Seconds left after `done` of `total` steps.
    fn remaining(start: Instant, done: u64, total: u64) -> Option<f64> {
        (done > 0).then(|| start.elapsed().as_secs_f64() / done as f64 * total.saturating_sub(done) as f64)
    }

    pub(super) fn video(job: &DepthJob, opening: Opening<'_>, cancel: &AtomicBool, progress: OnProgress<'_>) -> Result<DepthReport, Failure> {
        progress(Progress::default());
        let staged = StagedOutput::create(&job.output, Codec::ProRes, job.replace).map_err(|e| e.to_string())?;
        let (tx, frames) = sync_channel(2);
        let (input, side) = (job.input.clone(), job.short_side);
        let decoding = std::thread::Builder::new()
            .name("projekt-depth-decode".into())
            .spawn(move || {
                if let Err(e) = decode(&input, side, &tx) {
                    let _ = tx.send(Decoded::Failed(e));
                }
            })
            .map_err(|e| e.to_string())?;
        let result = compute(job, opening, cancel, progress, &staged, &frames);
        // Its next send fails: the source file is closed when this function returns.
        drop(frames);
        let _ = decoding.join();
        let mut report = result?;
        cancelled(cancel)?;
        report.path = staged.publish().map_err(|e| e.to_string())?.path;
        Ok(report)
    }

    fn compute(
        job: &DepthJob,
        opening: Opening<'_>,
        cancel: &AtomicBool,
        progress: OnProgress<'_>,
        staged: &StagedOutput,
        frames: &Receiver<Decoded>,
    ) -> Result<DepthReport, Failure> {
        let Decoded::Opened(source) = next(frames, cancel)? else { return Err(Failure::Other(t!("video.no_frame_decoded"))) };
        let size = source.size;
        let mut model = Estimator::open(opening, size, cancel)?;
        let result = estimate(job, cancel, progress, staged, frames, &source, &mut model);
        let (accelerator, inference) = (model.accelerator.clone(), model.average());
        // Also after an error or a cancellation: the program may be about to end.
        model.worker.close(CLOSE);
        let (frames, duration) = result?;
        Ok(DepthReport { path: PathBuf::new(), width: size.0, height: size.1, frames, duration, accelerator, inference })
    }

    /// Both passes. Returns the number of frames and the length written.
    fn estimate(
        job: &DepthJob,
        cancel: &AtomicBool,
        progress: OnProgress<'_>,
        staged: &StagedOutput,
        frames: &Receiver<Decoded>,
        source: &Source,
        model: &mut Estimator,
    ) -> Result<(u64, f64), Failure> {
        let mut state = Progress {
            stage: Stage::Estimating,
            total: (source.duration * source.fps).round().max(1.0) as u64,
            accelerator: model.accelerator.clone(),
            ..Default::default()
        };
        progress(state.clone());
        let step = if source.fps.is_finite() && source.fps > 0.0 { 1.0 / source.fps } else { 1.0 / 25.0 };
        let mut scratch = Scratch::create(staged.path().with_extension("values"))?;
        let mut smoother = Smoother::new(job.smoothing);
        let mut range = DepthRange::default();
        let mut times: Vec<f64> = Vec::new();
        let start = Instant::now();
        while let Decoded::Frame { picture, seconds } = next(frames, cancel)? {
            let mut values = model.estimate(times.len() as u64, picture, cancel)?;
            smoother.apply(&mut values);
            range.include(&values);
            scratch.push(&values)?;
            // A reader counts from the first frame: it is at 0.
            times.push(match (times.last(), seconds) {
                (None, _) => 0.0,
                (Some(last), Some(s)) if s > *last => s,
                (Some(last), _) => last + step,
            });
            state.frame = times.len() as u64;
            state.total = state.total.max(state.frame);
            state.remaining = remaining(start, state.frame, state.total);
            progress(state.clone());
        }
        let Some(last) = times.last().copied() else { return Err(Failure::Other(t!("video.no_frame_decoded"))) };
        // The exact length of the source: both loop together.
        let end = if source.duration > last { source.duration } else { last + step };

        state = Progress { stage: Stage::Writing, frame: 0, total: times.len() as u64, remaining: None, ..state };
        progress(state.clone());
        let mut writer = GrayWriter::create(staged.path(), source.size, source.display, source.time_base, source.fps).map_err(|e| e.to_string())?;
        let start = Instant::now();
        let mut still = Vec::new();
        scratch.read(source.size.0 as usize * source.size.1 as usize, &mut |k, values| {
            cancelled(cancel)?;
            still = to_gray16(values, range, job.near_white);
            writer.write(&still, times[k]).map_err(|e| e.to_string())?;
            state.frame = k as u64 + 1;
            state.remaining = remaining(start, state.frame, state.total);
            progress(state.clone());
            Ok(())
        })?;
        // Sound longer than the picture: the last frame again, at the same rate, rather than one long
        // frame that would lower the rate the readers announce.
        let mut next = last + step;
        while next + step * 0.5 < end {
            cancelled(cancel)?;
            writer.write(&still, next).map_err(|e| e.to_string())?;
            next += step;
        }
        writer.finish(end).map_err(|e| e.to_string())?;
        Ok((times.len() as u64, end))
    }
}

/// `12 s`, `3 min 05 s`, `1 h 02 min`.
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    match s {
        0..60 => format!("{s} s"),
        60..3600 => format!("{} min {:02} s", s / 60, s % 60),
        _ => format!("{} h {:02} min", s / 3600, s / 60 % 60),
    }
}

// ---------------------------------------------------------------------------------------------
// Command line

/// What `--depth` asks for.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandLine {
    pub job: DepthJob,
    pub cpu: bool,
    /// `--accept-download`: the agreement, given in advance.
    pub accept: bool,
    /// `--files`: local files to install from.
    pub files: Option<PathBuf>,
}

/// Arguments after `--depth`.
pub fn parse(args: &[&str]) -> Result<CommandLine, String> {
    let (mut input, mut output, mut files) = (None, None, None);
    let (mut short_side, mut smoothing) = (DEFAULT_SHORT_SIDE, 0.0);
    let (mut near_white, mut replace, mut cpu, mut accept) = (false, false, false, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().ok_or_else(|| t!("export.cli.error.missing", option = a));
        match *a {
            "--output" => output = Some(PathBuf::from(value()?)),
            "--files" => files = Some(PathBuf::from(value()?)),
            "--size" => {
                let n = value()?.parse::<u32>().ok().filter(|n| SIDES.contains(n));
                short_side = n.ok_or_else(|| t!("depth.cli.error.size", min = SIDES.start(), max = SIDES.end()))? / PATCH * PATCH;
            }
            "--smoothing" => {
                let v = value()?.parse::<f32>().ok().filter(|v| (0.0..=MAX_SMOOTHING).contains(v));
                smoothing = v.ok_or_else(|| t!("depth.cli.error.smoothing", max = MAX_SMOOTHING))?;
            }
            "--near-white" => near_white = true,
            "--replace" => replace = true,
            "--cpu" => cpu = true,
            "--accept-download" => accept = true,
            other if other.starts_with('-') => return Err(t!("cli.error.unknown_option", option = other)),
            path if input.is_none() => input = Some(PathBuf::from(path)),
            _ => return Err(t!("depth.cli.usage")),
        }
    }
    let (Some(input), Some(output)) = (input, output) else { return Err(t!("depth.cli.usage")) };
    Ok(CommandLine { job: DepthJob { input, output, short_side, smoothing, near_white, replace }, cpu, accept, files })
}

/// Installs what is missing: from local files, or by a download if the user agrees.
fn prepare(store: &Store, line: &CommandLine) -> Result<(), String> {
    use std::io::{BufRead, IsTerminal, Write};
    let never = AtomicBool::new(false);
    if store.missing().is_empty() {
        return Ok(());
    }
    if let Some(path) = &line.files {
        return store.import(path, &never);
    }
    let missing = store.missing();
    eprintln!("{}", t!("depth.files.intro"));
    for p in &missing {
        eprintln!("  - {}", t!("depth.files.line", name = p.name, size = depth_files::megabytes(p.size), host = p.host(), licence = p.licence));
        eprintln!("    {}", p.url);
    }
    let total = depth_files::megabytes(missing.iter().map(|p| p.size).sum());
    eprintln!("{}", t!("depth.files.total", size = total, folder = store.folder.display()));
    if !line.accept {
        if !std::io::stdin().is_terminal() {
            return Err(t!("depth.cli.error.agreement"));
        }
        eprint!("{} ", t!("depth.cli.question"));
        let _ = std::io::stderr().flush();
        let mut answer = String::new();
        std::io::stdin().lock().read_line(&mut answer).map_err(|e| e.to_string())?;
        if !["o", "oui", "y", "yes"].contains(&answer.trim().to_lowercase().as_str()) {
            return Err(t!("depth.cli.error.agreement"));
        }
    }
    let mut last = Instant::now();
    store.download(&depth_files::fetch, &never, &mut |n, total| {
        if last.elapsed() > Duration::from_millis(250) || n == total {
            last = Instant::now();
            eprint!("\r{}  ", t!("depth.files.progress", done = depth_files::megabytes(n), total = depth_files::megabytes(total)));
        }
    })?;
    eprintln!();
    Ok(())
}

/// Text of a progress.
pub fn progress_text(p: &Progress) -> String {
    let left = p.remaining.map_or_else(|| "...".into(), clock);
    match p.stage {
        Stage::Opening => t!("depth.progress.opening"),
        Stage::Estimating => t!("depth.progress.estimating", frame = p.frame, total = p.total, left = left),
        Stage::Writing => t!("depth.progress.writing", frame = p.frame, total = p.total, left = left),
    }
}

/// `projekt --depth`.
pub fn command(line: &CommandLine) -> Result<(), String> {
    check_output(&line.job)?;
    let store = Store::open()?;
    prepare(&store, line)?;
    let accelerator = if line.cpu { Accelerator::Cpu } else { Accelerator::Gpu };
    if line.cpu {
        eprintln!("{}", t!("depth.cpu.slow"));
    }
    let started = Instant::now();
    let (mut last, mut told) = (Instant::now(), false);
    let report = run(&line.job, &store, accelerator, &AtomicBool::new(false), &mut |p| {
        if !told && !p.accelerator.is_empty() {
            told = true;
            eprintln!("{}", t!("depth.accelerator", name = p.accelerator));
        }
        if last.elapsed() > Duration::from_millis(250) || p.frame == p.total {
            last = Instant::now();
            eprint!("\r{}    ", progress_text(&p));
        }
    });
    eprintln!();
    let r = report.map_err(|e| match e {
        Failure::Gpu(e) => format!("{e}\n{}", t!("depth.cli.try_cpu")),
        e => e.to_string(),
    })?;
    println!(
        "{}",
        t!(
            "depth.cli.done",
            path = r.path.display(),
            frames = r.frames,
            width = r.width,
            height = r.height,
            duration = format!("{:.3}", r.duration),
            seconds = format!("{:.1}", started.elapsed().as_secs_f64()),
            inference = format!("{:.0}", r.inference)
        )
    );
    println!("{}", t!("depth.relative"));
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use projekt_engine::depth_model::DepthEstimator;

    /// Stand-in for the model: the red of each pixel, plus what the test adds.
    pub(crate) struct Fake {
        pub pause: Duration,
    }

    impl DepthEstimator for Fake {
        fn accelerator(&self) -> String {
            "fake".into()
        }
        fn estimate(&mut self, p: &Picture) -> Result<Vec<f32>, String> {
            std::thread::sleep(self.pause);
            Ok(p.rgb.as_chunks::<3>().0.iter().map(|c| f32::from(c[0]) / 25.0).collect())
        }
    }

    pub(crate) fn fake(_: (u32, u32)) -> Loader {
        Box::new(|| Ok(Box::new(Fake { pause: Duration::ZERO })))
    }

    pub(crate) fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("projekt-depth-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    pub(crate) fn job(input: PathBuf, output: PathBuf) -> DepthJob {
        DepthJob { input, output, short_side: 126, smoothing: 0.0, near_white: false, replace: false }
    }

    fn files(d: &Path) -> Vec<String> {
        let mut v: Vec<_> = std::fs::read_dir(d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }

    /// Black on the left (far for the stand-in), white on the right (near).
    fn gradient(path: &Path) {
        image::RgbImage::from_fn(300, 150, |x, _| image::Rgb([(x * 255 / 299) as u8; 3])).save(path).unwrap();
    }

    #[test]
    fn a_picture_gives_a_picture_of_the_same_size_near_in_black() {
        let d = folder("picture");
        let input = d.join("a.png");
        gradient(&input);
        assert_eq!(default_output(&input), d.join("a_depth.exr"));
        for (name, near_white) in [("o.exr", false), ("o.png", false), ("w.png", true)] {
            let j = DepthJob { near_white, ..job(input.clone(), d.join(name)) };
            let r = run_with(&j, &fake, &AtomicBool::new(false), &mut |_| ()).unwrap();
            assert_eq!((r.width, r.height, r.frames), (300, 150, 1));
            let o = image::open(&r.path).unwrap().to_rgb32f();
            let (left, right) = (o.get_pixel(0, 70)[0], o.get_pixel(299, 70)[0]);
            assert!(if near_white { left < 0.01 && right > 0.99 } else { left > 0.99 && right < 0.01 }, "{name}: {left} {right}");
        }
        assert_eq!(files(&d), ["a.png", "o.exr", "o.png", "w.png"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_existing_file_is_never_touched_without_an_agreement() {
        let d = folder("existing");
        let input = d.join("a.png");
        gradient(&input);
        let output = d.join("o.exr");
        std::fs::write(&output, b"precious").unwrap();
        let go = AtomicBool::new(false);
        let mut j = job(input.clone(), output.clone());
        assert!(run_with(&j, &|_| panic!("not even opened"), &go, &mut |_| ()).is_err());
        // Accepted, but cancelled or failed: still there.
        j.replace = true;
        assert_eq!(run_with(&j, &fake, &AtomicBool::new(true), &mut |_| ()), Err(Failure::Cancelled));
        let gpu = |_: (u32, u32)| -> Loader { Box::new(|| Err(LoadError::Gpu("no card".into()))) };
        assert!(matches!(run_with(&j, &gpu, &go, &mut |_| ()), Err(Failure::Gpu(e)) if e.contains("no card")));
        assert_eq!(std::fs::read(&output).unwrap(), b"precious");
        assert_eq!(files(&d), ["a.png", "o.exr"]);
        run_with(&j, &fake, &go, &mut |_| ()).unwrap();
        assert_ne!(std::fs::read(&output).unwrap(), b"precious");
        // The source itself, or a format that cannot hold the result.
        assert!(run_with(&DepthJob { replace: true, ..job(input.clone(), input.clone()) }, &fake, &go, &mut |_| ()).is_err());
        assert!(run_with(&job(input.clone(), d.join("o.jpg")), &fake, &go, &mut |_| ()).is_err());
        assert!(run_with(&job(d.join("none.png"), d.join("n.exr")), &fake, &go, &mut |_| ()).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_command_line_is_read() {
        let l = parse(&["in.mp4", "--output", "o.mov", "--size", "380", "--smoothing", "0.5", "--near-white", "--cpu", "--accept-download"]).unwrap();
        assert_eq!((l.job.short_side, l.job.smoothing, l.job.near_white, l.cpu, l.accept, l.job.replace), (378, 0.5, true, true, true, false));
        assert_eq!(parse(&["in.mp4", "--output", "o.mov"]).unwrap().job.short_side, DEFAULT_SHORT_SIDE);
        for bad in [&["in.mp4"][..], &["--output", "o.mov"], &["a", "b", "--output", "o"], &["a", "--output", "o", "--size", "9"], &["a", "--output", "o", "--smoothing", "2"], &["a", "--output"], &["a", "--output", "o", "--x"]] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
        assert_eq!((clock(12.4), clock(185.0), clock(3720.0)), ("12 s".into(), "3 min 05 s".into(), "1 h 02 min".into()));
    }

    #[cfg(feature = "video")]
    mod video {
        use super::*;
        use projekt_video::depth::GrayWriter;
        use projekt_video::{DecoderOptions, HwBackend, VideoDecoder};

        const TIMES: [f64; 6] = [0.0, 0.04, 0.08, 0.2, 0.24, 0.28];
        const END: f64 = 0.4;

        /// Flat frames, brighter and brighter, at an uneven rate.
        fn source(path: &Path) {
            let mut w = GrayWriter::create(path, (320, 180), (320, 180), (1, 25), 25.0).unwrap();
            for (k, t) in TIMES.iter().enumerate() {
                w.write(&vec![(k as u16) * 10_000 + 5_000; 320 * 180], *t).unwrap();
            }
            w.finish(END).unwrap();
        }

        /// Time and level (0 to 1) of every frame, and the length.
        fn read(path: &Path) -> (Vec<(f64, f32)>, f64) {
            let mut d = VideoDecoder::open(path, DecoderOptions { hw: HwBackend::Software, ..Default::default() }).unwrap();
            let duration = d.info().duration;
            let mut v = Vec::new();
            while let Some(f) = d.next_frame().unwrap() {
                let at = (f.width * (f.height / 2) + f.width / 2) as usize * 2;
                v.push((f.pts_seconds.unwrap(), (f32::from(u16::from_le_bytes([f.data[at], f.data[at + 1]])) - 64.0) / 876.0));
            }
            (v, duration)
        }

        #[test]
        fn a_video_keeps_its_timing_and_is_normalized_as_a_whole() {
            let d = folder("video");
            let input = d.join("a.mov");
            source(&input);
            assert_eq!(default_output(&input), d.join("a_depth.mov"));
            let mut stages = Vec::new();
            let r = run_with(&job(input.clone(), d.join("o.mov")), &fake, &AtomicBool::new(false), &mut |p| stages.push((p.stage, p.frame, p.accelerator))).unwrap();
            assert_eq!((r.frames, r.width, r.height, r.accelerator.as_str()), (6, 224, 126, "fake"));
            assert_eq!(stages.last(), Some(&(Stage::Writing, 6, "fake".to_string())));
            let (frames, duration) = read(&r.path);
            assert!((duration - read(&input).1).abs() < 1e-4 && (duration - END).abs() < 1e-3, "{duration}");
            // The frames of the source, then the last one again until the end.
            assert!(frames.len() >= TIMES.len() && frames[5..].iter().all(|f| (f.1 - frames[5].1).abs() < 0.01), "{frames:?}");
            for (k, ((t, level), wanted)) in frames.iter().zip(TIMES).enumerate() {
                assert!((t - wanted).abs() < 1e-4, "{t} for {wanted}");
                // Flat frames: normalized one by one, they would all be the same grey.
                assert!((level - (1.0 - k as f32 / 5.0)).abs() < 0.02, "frame {k}: {level}");
            }
            // Smoothed, the last frame is not reached.
            let j = DepthJob { smoothing: 0.5, near_white: true, ..job(input, d.join("s.mov")) };
            let (smooth, _) = read(&run_with(&j, &fake, &AtomicBool::new(false), &mut |_| ()).unwrap().path);
            assert!(smooth[1].1 - smooth[0].1 < smooth[4].1 - smooth[3].1, "{smooth:?}");
            assert_eq!(files(&d), ["a.mov", "o.mov", "s.mov"]);
            let _ = std::fs::remove_dir_all(&d);
        }

        #[test]
        fn a_cancelled_video_leaves_nothing_and_loses_nothing() {
            let d = folder("cancel");
            let (input, output) = (d.join("a.mov"), d.join("o.mov"));
            source(&input);
            std::fs::write(&output, b"precious").unwrap();
            let j = DepthJob { replace: true, ..job(input, output.clone()) };
            for at in [Stage::Estimating, Stage::Writing] {
                let cancel = AtomicBool::new(false);
                let r = run_with(&j, &fake, &cancel, &mut |p| {
                    if p.stage == at && p.frame == 2 {
                        cancel.store(true, Ordering::Relaxed);
                    }
                });
                assert_eq!(r, Err(Failure::Cancelled), "{at:?}");
                assert_eq!(std::fs::read(&output).unwrap(), b"precious");
                assert_eq!(files(&d), ["a.mov", "o.mov"]);
            }
            let _ = std::fs::remove_dir_all(&d);
        }

        #[test]
        fn the_scratch_file_is_precise_and_never_left_behind() {
            let d = folder("scratch");
            let mut s = super::super::video::Scratch::create(d.join("v")).unwrap();
            if cfg!(unix) {
                assert!(files(&d).is_empty());
            }
            let frames = [(0..500).map(|v| v as f32 / 50.0 - 3.0).collect::<Vec<_>>(), vec![2.0; 500]];
            for f in &frames {
                s.push(f).unwrap();
            }
            let mut seen = 0;
            s.read(500, &mut |k, v| {
                seen += 1;
                assert!(v.iter().zip(&frames[k]).all(|(a, b)| (a - b).abs() < 10.0 / 4000.0));
                Ok(())
            })
            .unwrap();
            assert_eq!((seen, files(&d).len()), (2, 0));
            let _ = std::fs::remove_dir_all(&d);
        }
    }
}
