//! Depth estimated by a neural network from an ordinary picture: Depth Anything V2 Small (ONNX,
//! fp16), run by ONNX Runtime with its WebGPU plug-in. Measurements and choices:
//! docs/dev/td/profondeur-ia.md.
//!
//! # Files
//!
//! Neither the model nor the libraries are part of Projekt: [`DepthFiles`] gives where they are.
//! **The caller has checked their SHA-256** (`projekt-app`, `depth_files`): this module downloads
//! nothing and loads what it is given. ONNX Runtime is opened at run time (`ort`, `load-dynamic`),
//! once per process.
//!
//! # Accelerator
//!
//! ONNX Runtime silently moves to the processor what the graphics card does not take. Here that is
//! refused: the input size is frozen (no shape computation left for the processor) and the
//! fallback is disabled, so [`load`] fails with [`LoadError::Gpu`] instead. Computing on the
//! processor is a separate, explicit choice ([`Accelerator::Cpu`]), several times slower.
//!
//! # Depth
//!
//! The model gives a relative depth without unit, **large when near**. The depth nodes of Projekt
//! (`texture.depth_camera`, the `depth` output of `texture.render3d`) have near at 0 (black) and
//! far at 1 (white): [`to_gray16`] inverts it. The range comes from a [`DepthRange`] taken over a
//! whole video, never from one frame: the depth would pump.
//!
//! # Worker
//!
//! [`DepthWorker`] owns the model on its own thread. A render thread submits a picture only when
//! the worker is idle and reads the results without waiting ([`DepthWorker::poll`]); an offline
//! computation waits for each one ([`DepthWorker::wait`]). A panic becomes an error.

use std::any::Any;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use ort::environment::Environment;
use ort::memory::DeviceType;
use ort::session::{Session, builder::GraphOptimizationLevel};
use ort::value::Tensor;
use projekt_i18n::t;

/// The sides of the input of the model are multiples of this (its patch size).
pub const PATCH: u32 = 14;
/// Shorter sides offered: fast, default, fine.
pub const SHORT_SIDES: [u32; 3] = [252, 378, 518];
pub const DEFAULT_SHORT_SIDE: u32 = 378;
/// Longest side over shortest side beyond which a picture is squeezed.
const MAX_RATIO: f64 = 4.0;

/// Input size for a picture of `width` x `height`: its shorter side is `short_side`, the other one
/// keeps the ratio, to the nearest multiple of [`PATCH`].
pub fn input_size(width: u32, height: u32, short_side: u32) -> (u32, u32) {
    let short = (short_side / PATCH).max(1) * PATCH;
    let (w, h) = (f64::from(width.max(1)), f64::from(height.max(1)));
    let ratio = (w.max(h) / w.min(h)).min(MAX_RATIO);
    let long = ((f64::from(short) * ratio / f64::from(PATCH)).round() as u32).max(1) * PATCH;
    if width >= height { (long, short) } else { (short, long) }
}

/// An upright RGB picture, 8 bits per channel, rows without padding.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
}

/// Input of the model: channels first, ImageNet mean and deviation.
fn model_input(rgb: &[u8]) -> Vec<f32> {
    const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
    const DEVIATION: [f32; 3] = [0.229, 0.224, 0.225];
    let n = rgb.len() / 3;
    let mut out = vec![0.0; n * 3];
    for (c, plane) in out.chunks_exact_mut(n.max(1)).enumerate() {
        let (scale, offset) = (1.0 / (255.0 * DEVIATION[c]), -MEAN[c] / DEVIATION[c]);
        for (o, p) in plane.iter_mut().zip(rgb.as_chunks::<3>().0) {
            *o = f32::from(p[c]) * scale + offset;
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// From the raw values to a picture

/// Range of the raw values of a whole video.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DepthRange {
    pub min: f32,
    pub max: f32,
}

impl Default for DepthRange {
    /// Empty: any value enlarges it.
    fn default() -> Self {
        Self { min: f32::INFINITY, max: f32::NEG_INFINITY }
    }
}

impl DepthRange {
    pub fn include(&mut self, values: &[f32]) {
        for v in values.iter().filter(|v| v.is_finite()) {
            self.min = self.min.min(*v);
            self.max = self.max.max(*v);
        }
    }
}

/// Raw values (large when near) to 16-bit grey: near black and far white, the convention of the
/// other depth nodes, or the opposite with `near_white`. A flat range gives mid grey.
pub fn to_gray16(values: &[f32], range: DepthRange, near_white: bool) -> Vec<u16> {
    let span = range.max - range.min;
    values
        .iter()
        .map(|v| {
            // Not a number: as far as possible, like a hole.
            let near = if !(span > 0.0) { 0.5 } else if v.is_finite() { ((v - range.min) / span).clamp(0.0, 1.0) } else { 0.0 };
            ((if near_white { near } else { 1.0 - near }) * 65_535.0).round() as u16
        })
        .collect()
}

/// Smoothing over time: each value keeps `weight` (0 to 0.95) of the previous result.
pub struct Smoother {
    weight: f32,
    previous: Vec<f32>,
}

impl Smoother {
    pub fn new(weight: f32) -> Self {
        Self { weight: if weight.is_finite() { weight.clamp(0.0, 0.95) } else { 0.0 }, previous: Vec::new() }
    }

    pub fn apply(&mut self, values: &mut [f32]) {
        if self.weight <= 0.0 {
            return;
        }
        if self.previous.len() == values.len() {
            for (v, p) in values.iter_mut().zip(&self.previous) {
                let mixed = p * self.weight + *v * (1.0 - self.weight);
                if mixed.is_finite() {
                    *v = mixed;
                }
            }
        }
        self.previous.clear();
        self.previous.extend_from_slice(values);
    }
}

// ---------------------------------------------------------------------------------------------
// Model

/// Files of the runtime and of the model, already verified by the caller.
#[derive(Clone, Debug, PartialEq)]
pub struct DepthFiles {
    /// ONNX Runtime library.
    pub runtime: PathBuf,
    /// Its WebGPU plug-in.
    pub webgpu: PathBuf,
    /// Libraries the plug-in looks for by name, opened before it (Windows: the shader compiler).
    pub preload: Vec<PathBuf>,
    pub model: PathBuf,
}

/// Where the model runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Accelerator {
    /// The graphics card, through WebGPU (Vulkan or Direct3D 12). Never a silent fallback.
    #[default]
    Gpu,
    /// The processor: works everywhere, several times slower.
    Cpu,
}

/// Why the model could not be opened.
#[derive(Clone, Debug, PartialEq)]
pub enum LoadError {
    /// The graphics card cannot be used: the processor still may.
    Gpu(String),
    Other(String),
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Gpu(e) => f.write_str(&t!("engine.depth.error.gpu", error = e)),
            LoadError::Other(e) => f.write_str(e),
        }
    }
}

/// Something that estimates depth: the real model, or a stand-in in the tests.
pub trait DepthEstimator {
    /// What it really runs on, to show to the user.
    fn accelerator(&self) -> String;
    /// Raw values of `picture` (large when near), one per pixel.
    fn estimate(&mut self, picture: &Picture) -> Result<Vec<f32>, String>;
}

/// Runtime libraries of Visual C++ the files need and that this system does not have.
#[cfg(windows)]
fn missing_visual_cpp(accelerator: Accelerator) -> Vec<&'static str> {
    let mut names = vec!["MSVCP140.dll", "VCRUNTIME140.dll", "VCRUNTIME140_1.dll"];
    if accelerator == Accelerator::Gpu {
        names.push("MSVCP140_ATOMIC_WAIT.dll");
    }
    // SAFETY: Microsoft's own runtime, looked up like the libraries that need it will.
    names.retain(|n| unsafe { libloading::Library::new(n) }.is_err());
    names
}

/// Opens `path` and checks that it is an ONNX Runtime `ort` can use. After a failed opening, `ort`
/// (2.0.0-rc.13) believes its library is there and the process crashes, at the latest when it
/// ends: it must only ever be given a library that works.
fn check_runtime(path: &Path) -> Result<libloading::Library, String> {
    // SAFETY: verified by the caller; the function has this signature in every version.
    unsafe {
        let library = libloading::Library::new(path).map_err(|e| e.to_string())?;
        let base = library.get::<unsafe extern "C" fn() -> *const ort::sys::OrtApiBase>(b"OrtGetApiBase").map_err(|e| e.to_string())?();
        let base = base.as_ref().ok_or("OrtGetApiBase")?;
        if (base.GetApi)(ort::sys::ORT_API_VERSION).is_null() {
            let version = std::ffi::CStr::from_ptr((base.GetVersionString)()).to_string_lossy();
            return Err(format!("ONNX Runtime {version} < 1.{}", ort::sys::ORT_API_VERSION));
        }
        Ok(library)
    }
}

/// Opens ONNX Runtime (once per process) and returns its environment.
fn environment(files: &DepthFiles) -> Result<Arc<Environment>, String> {
    static READY: Mutex<bool> = Mutex::new(false);
    let mut ready = READY.lock().unwrap_or_else(|e| e.into_inner());
    if !*ready {
        let library = check_runtime(&files.runtime).map_err(|e| t!("engine.depth.error.runtime", error = e))?;
        let options = ort::init_from(&files.runtime).map_err(|e| t!("engine.depth.error.runtime", error = e))?;
        drop(library);
        // The Windows builds of Microsoft report usage by default: never from here.
        options.with_name("projekt").with_telemetry(false).commit();
        *ready = true;
    }
    let env = Environment::current().map_err(|e| t!("engine.depth.error.runtime", error = e))?;
    env.set_log_level(ort::logging::LogLevel::Error);
    Ok(env)
}

/// Registers the WebGPU plug-in, once per process.
fn register_webgpu(env: &Arc<Environment>, files: &DepthFiles) -> Result<(), String> {
    static DONE: Mutex<bool> = Mutex::new(false);
    let mut done = DONE.lock().unwrap_or_else(|e| e.into_inner());
    if *done {
        return Ok(());
    }
    for library in &files.preload {
        // SAFETY: verified by the caller. Kept open: the plug-in finds it by name.
        let opened = unsafe { libloading::Library::new(library) }.map_err(|e| e.to_string())?;
        std::mem::forget(opened);
    }
    env.register_ep_library("webgpu", &files.webgpu).map_err(|e| e.to_string())?;
    *done = true;
    Ok(())
}

/// The real model, for pictures of one size.
struct Model {
    session: Session,
    input: String,
    size: (u32, u32),
    accelerator: String,
}

/// Opens the model for pictures of `size` (see [`input_size`]) and runs it once, since the first
/// run is slow. Takes from a second to several: never on a render thread.
pub fn load(files: &DepthFiles, accelerator: Accelerator, size: (u32, u32)) -> Result<Box<dyn DepthEstimator>, LoadError> {
    #[cfg(windows)]
    {
        let missing = missing_visual_cpp(accelerator);
        if !missing.is_empty() {
            return Err(LoadError::Other(t!("engine.depth.error.visual_cpp", files = missing.join(", "))));
        }
    }
    let env = environment(files).map_err(LoadError::Other)?;
    let wrap = |e: String| match accelerator {
        Accelerator::Gpu => LoadError::Gpu(e),
        Accelerator::Cpu => LoadError::Other(t!("engine.depth.error.model", error = e)),
    };
    let mut model = open(&env, files, accelerator, size).map_err(wrap)?;
    let blank = Picture { width: size.0, height: size.1, rgb: vec![127; (size.0 * size.1 * 3) as usize] };
    model.estimate(&blank).map_err(wrap)?;
    Ok(Box::new(model))
}

fn open(env: &Arc<Environment>, files: &DepthFiles, accelerator: Accelerator, size: (u32, u32)) -> Result<Model, String> {
    fn text(e: impl fmt::Display) -> String {
        e.to_string()
    }
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
    let mut builder = Session::builder()
        .map_err(text)?
        .with_optimization_level(GraphOptimizationLevel::All)
        .map_err(text)?
        .with_intra_threads(threads)
        .map_err(text)?;
    for (name, value) in [("batch_size", 1), ("height", i64::from(size.1)), ("width", i64::from(size.0))] {
        builder = builder.with_dimension_override(name, value).map_err(text)?;
    }
    let mut label = t!("engine.depth.accelerator.cpu");
    if accelerator == Accelerator::Gpu {
        register_webgpu(env, files)?;
        let devices: Vec<_> = env
            .devices()
            .filter(|d| d.ep().is_ok_and(|n| n.contains("WebGpu")) && d.hardware_device().ty() == DeviceType::GPU)
            .collect();
        if devices.is_empty() {
            return Err(t!("engine.depth.error.no_device"));
        }
        // The plug-in picks the card itself: it is only named when there is no doubt.
        let mut vendors: Vec<&str> = devices.iter().filter_map(|d| d.hardware_device().vendor().ok()).filter(|v| !v.is_empty()).collect();
        vendors.sort_unstable();
        vendors.dedup();
        label = match vendors[..] {
            [vendor] => t!("engine.depth.accelerator.gpu_named", vendor = vendor),
            _ => t!("engine.depth.accelerator.gpu"),
        };
        builder = builder
            .with_disable_cpu_fallback()
            .map_err(text)?
            .with_devices(devices.into_iter().take(1), None)
            .map_err(text)?;
    }
    let session = builder.commit_from_file(&files.model).map_err(text)?;
    let input = session.inputs().first().map(|i| i.name().to_string()).ok_or("no input")?;
    Ok(Model { session, input, size, accelerator: label })
}

impl DepthEstimator for Model {
    fn accelerator(&self) -> String {
        self.accelerator.clone()
    }

    fn estimate(&mut self, picture: &Picture) -> Result<Vec<f32>, String> {
        check_picture(picture)?;
        if (picture.width, picture.height) != self.size {
            return Err(format!("{}x{} instead of {}x{}", picture.width, picture.height, self.size.0, self.size.1));
        }
        let shape = [1i64, 3, i64::from(picture.height), i64::from(picture.width)];
        let tensor = Tensor::from_array((shape, model_input(&picture.rgb))).map_err(|e| e.to_string())?;
        let outputs = self.session.run(ort::inputs![self.input.as_str() => tensor]).map_err(|e| e.to_string())?;
        let (_, values) = outputs[0].try_extract_tensor::<f32>().map_err(|e| e.to_string())?;
        if values.len() != picture.rgb.len() / 3 {
            return Err(format!("{} values for {}x{}", values.len(), picture.width, picture.height));
        }
        Ok(values.to_vec())
    }
}

fn check_picture(p: &Picture) -> Result<(), String> {
    if p.width > 0 && p.height > 0 && u64::from(p.width) * u64::from(p.height) * 3 == p.rgb.len() as u64 {
        Ok(())
    } else {
        Err(format!("{} bytes for {}x{}", p.rgb.len(), p.width, p.height))
    }
}

// ---------------------------------------------------------------------------------------------
// Worker

/// What the worker reports, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum DepthEvent {
    /// The model is open, on this accelerator.
    Ready(String),
    /// The model cannot be opened: the worker has stopped.
    Failed(LoadError),
    /// Result of the picture submitted with this number.
    Depth { id: u64, values: Result<Vec<f32>, String>, inference: Duration },
}

/// Opens the model, on the thread of the worker.
pub type Loader = Box<dyn FnOnce() -> Result<Box<dyn DepthEstimator>, LoadError> + Send>;

fn panic_text(payload: Box<dyn Any + Send>) -> String {
    let text = payload.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| payload.downcast_ref::<String>().cloned());
    t!("engine.depth.error.panic", error = text.unwrap_or_else(|| "?".into()))
}

/// The model on its own thread (see the module documentation).
pub struct DepthWorker {
    jobs: Option<Sender<(u64, Picture)>>,
    events: Receiver<DepthEvent>,
    /// True while the model opens, and while a picture is being processed.
    busy: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl DepthWorker {
    /// Worker of the real model.
    pub fn spawn(files: DepthFiles, accelerator: Accelerator, size: (u32, u32)) -> Result<Self, String> {
        Self::with_loader(Box::new(move || load(&files, accelerator, size)))
    }

    pub fn with_loader(loader: Loader) -> Result<Self, String> {
        let (jobs, inbox) = channel::<(u64, Picture)>();
        let (outbox, events) = channel();
        let busy = Arc::new(AtomicBool::new(true));
        let flag = busy.clone();
        let thread = std::thread::Builder::new()
            .name("projekt-depth".into())
            .spawn(move || {
                let opened = catch_unwind(AssertUnwindSafe(loader)).unwrap_or_else(|p| Err(LoadError::Other(panic_text(p))));
                let mut model = match opened {
                    Ok(m) => m,
                    Err(e) => {
                        let _ = outbox.send(DepthEvent::Failed(e));
                        return;
                    }
                };
                flag.store(false, Ordering::Release);
                if outbox.send(DepthEvent::Ready(model.accelerator())).is_err() {
                    return;
                }
                // Ends when the owner drops its sender.
                while let Ok((id, picture)) = inbox.recv() {
                    let started = Instant::now();
                    let values = catch_unwind(AssertUnwindSafe(|| model.estimate(&picture)))
                        .unwrap_or_else(|p| Err(panic_text(p)))
                        .map_err(|e| t!("engine.depth.error.inference", error = e));
                    flag.store(false, Ordering::Release);
                    if outbox.send(DepthEvent::Depth { id, values, inference: started.elapsed() }).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Self { jobs: Some(jobs), events, busy, thread: Some(thread) })
    }

    pub fn busy(&self) -> bool {
        self.busy.load(Ordering::Acquire)
    }

    /// Hands `picture` over if the worker is idle; false, and the picture is dropped, otherwise.
    /// Never waits.
    pub fn submit(&self, id: u64, picture: Picture) -> bool {
        let Some(jobs) = &self.jobs else { return false };
        if self.busy.swap(true, Ordering::AcqRel) {
            return false;
        }
        jobs.send((id, picture)).is_ok()
    }

    /// Next event, if any. Never waits.
    pub fn poll(&self) -> Option<DepthEvent> {
        self.events.try_recv().ok()
    }

    /// Waits for the next event (offline computation): `None` once `cancel` is true, or if the
    /// worker is gone.
    pub fn wait(&self, cancel: &AtomicBool) -> Option<DepthEvent> {
        loop {
            if cancel.load(Ordering::Relaxed) {
                return None;
            }
            match self.events.recv_timeout(Duration::from_millis(50)) {
                Ok(e) => return Some(e),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return None,
            }
        }
    }
}

impl DepthWorker {
    /// Ends the thread and waits for it, `limit` at most (a driver may be stuck): to be called
    /// before the process ends, since ONNX Runtime closes then. True if it has ended.
    pub fn close(mut self, limit: Duration) -> bool {
        self.jobs.take();
        let Some(thread) = self.thread.take() else { return true };
        let start = Instant::now();
        while !thread.is_finished() {
            if start.elapsed() > limit {
                return false;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        thread.join().is_ok()
    }
}

impl Drop for DepthWorker {
    /// Closes the queue: the thread ends after its current picture, without being waited for.
    fn drop(&mut self) {
        self.jobs.take();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake(fn(&Picture) -> Result<Vec<f32>, String>);

    impl DepthEstimator for Fake {
        fn accelerator(&self) -> String {
            "fake".into()
        }
        fn estimate(&mut self, picture: &Picture) -> Result<Vec<f32>, String> {
            (self.0)(picture)
        }
    }

    fn worker(f: fn(&Picture) -> Result<Vec<f32>, String>) -> DepthWorker {
        DepthWorker::with_loader(Box::new(move || Ok(Box::new(Fake(f))))).unwrap()
    }

    fn picture(v: u8) -> Picture {
        Picture { width: 2, height: 1, rgb: vec![v; 6] }
    }

    const GO: AtomicBool = AtomicBool::new(false);

    #[test]
    fn sizes_are_multiples_of_the_patch() {
        assert_eq!(input_size(1920, 1080, 378), (672, 378));
        assert_eq!(input_size(1080, 1920, 378), (378, 672));
        assert_eq!(input_size(640, 480, 378), (504, 378));
        assert_eq!(input_size(500, 500, 252), (252, 252));
        assert_eq!(input_size(10_000, 10, 378), (1512, 378));
        assert_eq!(input_size(0, 0, 0), (14, 14));
        for side in SHORT_SIDES {
            let (w, h) = input_size(1998, 1080, side);
            assert!(w % PATCH == 0 && h % PATCH == 0 && w % 2 == 0 && h % 2 == 0);
        }
    }

    #[test]
    fn near_is_black_and_far_is_white_like_the_other_depth_nodes() {
        let mut range = DepthRange::default();
        range.include(&[2.0, f32::NAN]);
        range.include(&[6.0, f32::INFINITY]);
        assert_eq!(range, DepthRange { min: 2.0, max: 6.0 });
        let values = [6.0, 4.0, 2.0, f32::NAN];
        assert_eq!(to_gray16(&values, range, false), [0, 32_768, 65_535, 65_535]);
        assert_eq!(to_gray16(&values, range, true), [65_535, 32_768, 0, 0]);
        // One flat picture, or nothing at all: no division by zero.
        assert_eq!(to_gray16(&[3.0], DepthRange { min: 3.0, max: 3.0 }, false), [32_768]);
        assert_eq!(to_gray16(&[3.0], DepthRange::default(), false), [32_768]);
    }

    #[test]
    fn smoothing_mixes_the_past_and_is_off_at_zero() {
        let mut off = Smoother::new(0.0);
        let mut on = Smoother::new(0.5);
        for (raw, smooth) in [(0.0, 0.0), (1.0, 0.5), (1.0, 0.75)] {
            let (mut a, mut b) = ([raw; 2], [raw; 2]);
            off.apply(&mut a);
            on.apply(&mut b);
            assert_eq!((a, b), ([raw; 2], [smooth; 2]));
        }
        // Another size starts again.
        let mut c = [4.0; 3];
        on.apply(&mut c);
        assert_eq!(c, [4.0; 3]);
    }

    #[test]
    fn the_input_is_planar_and_normalized() {
        let x = model_input(&[255, 0, 0, 0, 0, 255]);
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        assert!(near(x[0], (1.0 - 0.485) / 0.229) && near(x[1], -0.485 / 0.229), "{x:?}");
        assert!(near(x[4], -0.406 / 0.225) && near(x[5], (1.0 - 0.406) / 0.225), "{x:?}");
    }

    #[test]
    fn the_worker_answers_in_order_and_never_blocks_the_caller() {
        let w = worker(|p| {
            std::thread::sleep(Duration::from_millis(60));
            Ok(vec![f32::from(p.rgb[0]); 2])
        });
        assert_eq!(w.wait(&GO), Some(DepthEvent::Ready("fake".into())));
        assert!(w.submit(1, picture(9)));
        let start = Instant::now();
        assert!(!w.submit(2, picture(1)), "busy: refused, not queued");
        assert!(w.busy() && w.poll().is_none());
        assert!(start.elapsed() < Duration::from_millis(50));
        assert!(matches!(w.wait(&GO), Some(DepthEvent::Depth { id: 1, values: Ok(v), .. }) if v == [9.0, 9.0]));
        assert!(!w.busy());
        assert_eq!(w.wait(&AtomicBool::new(true)), None, "cancelled");
        assert!(w.submit(3, picture(1)));
        assert!(w.close(Duration::from_secs(10)), "ended after its picture");
    }

    #[test]
    fn a_panic_is_an_error_and_the_worker_goes_on() {
        let w = worker(|p| if p.rgb[0] == 0 { panic!("odd picture") } else { Ok(vec![1.0; 2]) });
        w.wait(&GO);
        assert!(w.submit(1, picture(0)));
        assert!(matches!(w.wait(&GO), Some(DepthEvent::Depth { values: Err(e), .. }) if e.contains("odd picture")));
        assert!(w.submit(2, picture(1)));
        assert!(matches!(w.wait(&GO), Some(DepthEvent::Depth { id: 2, values: Ok(_), .. })));
        let w = DepthWorker::with_loader(Box::new(|| panic!("broken file"))).unwrap();
        assert!(matches!(w.wait(&GO), Some(DepthEvent::Failed(LoadError::Other(e))) if e.contains("broken file")));
        assert_eq!(w.wait(&GO), None);
    }

    #[test]
    fn a_missing_runtime_is_a_readable_error() {
        let files = DepthFiles { runtime: "/nowhere/onnxruntime".into(), webgpu: "/nowhere/w".into(), preload: vec![], model: "/nowhere/m".into() };
        for accelerator in [Accelerator::Gpu, Accelerator::Cpu] {
            assert!(matches!(load(&files, accelerator, (14, 14)), Err(LoadError::Other(e)) if e.contains("nowhere")));
        }
    }
}
