//! "Calibrate with a camera" window: an assistant in four steps that finds which pixel of the
//! projector lights each point seen by a camera (see `docs/dev/td/calibrage-camera.md`).
//!
//! - [`projection`]: the images shown on the chosen screen, over the show;
//! - [`live`] and [`film`]: the measure, through a camera of the computer or from a video;
//! - [`measurement`]: the result, how to judge it, and its file beside the project;
//! - [`phone`]: the connection with the phone; [`review`]: the result drawn over the photo;
//! - [`steps`]: what each step shows.
//!
//! All the slow work is done by threads: the window only reads their news.

pub mod bench;
pub mod facade;
pub mod film;
pub mod live;
pub mod measurement;
mod phone;
pub mod projection;
mod review;
mod steps;
mod straighten;
mod unsaved;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;

use projekt_graph::structured_light::PatternSettings;
use projekt_i18n::t;
use projekt_video::camera::{self, Camera, CameraStatus, FormatRequest};

use crate::file_dialogs::{self, Pending, Request};
use crate::phone_link::hotspot::Manager;
use crate::phone_link::storage::ReceivedVideo;
use crate::screens::Screen;
use crate::theme;
use film::{Failure, Measured, Watch};
use live::Light;
use measurement::{Entry, Measurement, SaveError};
use phone::Phone;
use projection::{Event, Projection, Purpose, Stage, Stop};
use review::Review;

/// Extensions of the videos offered by the file chooser.
const VIDEOS: &[&str] = &["mp4", "mov", "m4v", "mkv", "webm", "avi", "mts", "3gp"];
const STRIPE: u32 = 8;
const WIDE_STRIPE: u32 = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Step {
    #[default]
    Choose,
    Frame,
    Measure,
    Check,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Source {
    #[default]
    Phone,
    Camera,
    File,
}

/// What the window asks to the application.
#[derive(Debug, Default)]
pub struct Outcome {
    /// To be shown to the user, whether the window is open or not.
    pub notices: Vec<String>,
    /// F10 was pressed on the projection: the performance view was asked for.
    pub performance_asked: bool,
}

/// Work done by a thread, whose answer is awaited. Dropped, it is cancelled.
struct Job<T> {
    cancel: Arc<AtomicBool>,
    /// Part done, as the bits of an `f32`.
    progress: Arc<AtomicU32>,
    answer: Receiver<T>,
    thread: Option<JoinHandle<()>>,
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl<T: Send + 'static> Job<T> {
    fn start(ctx: &egui::Context, work: impl FnOnce(&Watch) -> T + Send + 'static) -> Result<Self, String> {
        let (tell, answer) = std::sync::mpsc::channel();
        let (cancel, progress) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicU32::new(0)));
        let (asked, done, ctx) = (cancel.clone(), progress.clone(), ctx.clone());
        let thread = std::thread::Builder::new()
            .name("projekt-calibration".into())
            .spawn(move || {
                let report = |part: f32| {
                    done.store(part.to_bits(), Ordering::Relaxed);
                    ctx.request_repaint();
                };
                let result = work(&Watch { cancel: &asked, progress: &report });
                let _ = tell.send(result);
                ctx.request_repaint();
            })
            .map_err(|e| t!("calibration.error.thread", e = e))?;
        Ok(Self { cancel, progress, answer, thread: Some(thread) })
    }

    fn progress(&self) -> f32 {
        f32::from_bits(self.progress.load(Ordering::Relaxed))
    }

    /// The answer, once. `Some(None)`: the thread died without one.
    fn poll(&self) -> Option<Option<T>> {
        match self.answer.try_recv() {
            Ok(answer) => Some(Some(answer)),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(None),
        }
    }
}

/// The camera of the computer being watched.
struct Watched {
    name: String,
    camera: Arc<Camera>,
    texture: Option<egui::TextureHandle>,
    light: Option<Light>,
    sequence: u64,
}

impl Watched {
    fn open(name: String, previous: Option<Watched>) -> Self {
        // Waits for the previous one to release the device, unless a measure still holds it.
        let previous = previous.and_then(|w| Arc::into_inner(w.camera));
        let camera = Arc::new(Camera::open(name.clone(), FormatRequest::default(), previous));
        Self { name, camera, texture: None, light: None, sequence: 0 }
    }

    /// Follows the camera, for the preview.
    fn refresh(&mut self, ctx: &egui::Context) {
        if !matches!(self.camera.status(), CameraStatus::Running { .. }) {
            (self.texture, self.light) = (None, None);
        } else if self.camera.sequence() != self.sequence
            && let Some(frame) = self.camera.latest()
        {
            self.sequence = frame.sequence;
            let image = live::preview(&frame);
            self.light = Some(Light::of(&image));
            match &mut self.texture {
                Some(texture) => texture.set(image, egui::TextureOptions::LINEAR),
                None => self.texture = Some(ctx.load_texture("calibration-preview", image, egui::TextureOptions::LINEAR)),
            }
        }
        ctx.request_repaint_after(Duration::from_millis(40));
    }
}

pub struct Calibration {
    open: bool,
    step: Step,
    source: Source,
    /// Index of the screen in the detected list. `None`: one that is not the main one.
    screen: Option<usize>,
    slow: bool,
    wide: bool,

    /// Lists the screens, to notice that the one of the projection is gone.
    detect: projection::Detect,
    stage: Arc<Stage>,
    projection: Option<Projection>,
    /// Name of the screen and patterns of the last sequence that was launched.
    projected: Option<(String, PatternSettings)>,
    /// The sequence went to its end: the video is awaited.
    filmed: bool,

    hotspots: Manager,
    phone: Option<Phone>,
    watched: Option<Watched>,
    video: String,
    browse: Option<Pending>,

    /// Measure in progress; true if it uses the projection.
    job: Option<(Job<Result<Review, Failure>>, bool)>,
    failure: Option<Failure>,
    /// Why the projection stopped.
    stopped: Option<Stop>,

    review: Option<Review>,
    /// Name in the field, and whether the result shown is in a file.
    name: String,
    saved: bool,
    /// Project open now, and number of times it was replaced.
    project: Option<PathBuf>,
    generation: u32,
    /// The same, when what is being measured was projected or read.
    origin: (Option<PathBuf>, u32),
    /// Measurements in no file whose place was taken by another one.
    kept: unsaved::Kept,
    /// "View" waits for the answer about the measurement that is not saved.
    ask_view: Option<PathBuf>,
    /// Discarding the measurement shown waits for the answer: the measurement asked about.
    discarding: Option<Arc<Measurement>>,
    /// Phone videos received at the limit of unsaved measurements: read once a measure may start.
    pending_videos: Vec<ReceivedVideo>,
    /// Number of questions asked: each one opens as a new window, above the others.
    asked: u32,
    abandoned: Option<Arc<Measurement>>,
    saving_of: Option<Arc<Measurement>>,
    saving: Option<Job<Result<PathBuf, SaveError>>>,
    /// The name is taken: the user is asked.
    replace: bool,
    /// Result of the last saving or reading: true if it went well.
    message: Option<(bool, String)>,
    reading: Option<Job<Result<Review, String>>>,

    /// Folder of the measurements of the project, and what it holds.
    folder: Option<PathBuf>,
    entries: Vec<Entry>,
    /// Network left by a crash, being removed.
    recovery: Option<Receiver<String>>,
    /// Temporary networks being removed.
    leaving: Vec<JoinHandle<()>>,
    /// What the measurements are used for: straight image, several projectors.
    straighten: straighten::Straighten,
    /// Surfaces placed on the photo of a measurement.
    pub facade: facade::Facade,
}

impl Drop for Calibration {
    /// Projekt closes: the network of the machine must be back before the process ends.
    fn drop(&mut self) {
        self.close_phone();
        for thread in self.leaving.drain(..) {
            let _ = thread.join();
        }
    }
}

impl Calibration {
    /// `config`: the configuration folder of Projekt.
    pub fn new(config: &Path) -> Self {
        let hotspots = Manager::new(config);
        let stage = Arc::new(Stage::default());
        if crate::gui_test::enabled() {
            // The interface tests never open a camera of the machine.
            camera::set_hardware_enabled(false);
            bench::install(bench::CAMERA, bench::Scene { camera: [1280, 720] }, 30.0, stage.clone());
        }
        Self {
            open: false,
            step: Step::default(),
            source: Source::default(),
            screen: None,
            slow: false,
            wide: false,
            detect: crate::screens::detect,
            stage,
            projection: None,
            projected: None,
            filmed: false,
            recovery: recover(&hotspots),
            hotspots,
            phone: None,
            watched: None,
            video: String::new(),
            browse: None,
            job: None,
            failure: None,
            stopped: None,
            review: None,
            name: String::new(),
            saved: false,
            project: None,
            generation: 0,
            origin: (None, 0),
            kept: Vec::new(),
            ask_view: None,
            discarding: None,
            pending_videos: Vec::new(),
            asked: 0,
            abandoned: None,
            saving_of: None,
            saving: None,
            replace: false,
            message: None,
            reading: None,
            folder: None,
            entries: Vec::new(),
            leaving: Vec::new(),
            straighten: Default::default(),
            facade: facade::Facade::default(),
        }
    }

    fn close_phone(&mut self) {
        self.leaving.retain(|t| !t.is_finished());
        if let Some(phone) = self.phone.take() {
            self.leaving.extend(phone.leave());
        }
    }

    /// Line of the Projection menu.
    pub fn menu_item(&mut self, ui: &mut egui::Ui) {
        if ui.button(t!("calibration.menu")).on_hover_text(t!("calibration.menu_tooltip")).clicked() {
            self.open = true;
            self.refresh_entries();
            ui.close();
        }
    }

    /// Whether the calibration covers a screen.
    pub fn projecting(&self) -> bool {
        self.projection.is_some() || self.straighten.is_covering()
    }

    /// Escape in any window of Projekt gives the screen back. To be called before anything else
    /// reads the key.
    pub fn escape(&mut self, ctx: &egui::Context) {
        if self.projecting() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.stop(Stop::Asked);
        }
    }

    /// Ends the projection, and the measure that needs it.
    fn stop(&mut self, why: Stop) {
        self.straighten.uncover();
        let purpose = self.projection.take().map(|p| p.purpose());
        if self.job.as_ref().is_some_and(|(_, live)| *live) {
            self.job = None;
        }
        // Nothing to say when the user simply removes a still image.
        let still = matches!(purpose, None | Some(Purpose::Framing | Purpose::Card));
        if !(still && why == Stop::Asked) {
            self.stopped = Some(why);
        }
    }

    fn close(&mut self) {
        self.open = false;
        self.end_series();
        self.projection = None;
        self.job = None;
        self.watched = None;
        self.close_phone();
        self.browse = None;
        self.ask_view = None;
        self.discarding = None;
        (self.failure, self.stopped, self.filmed) = (None, None, false);
        // A result that is not in a file yet is kept: the window opens again on it.
        if self.step != Step::Check || self.saved {
            self.step = Step::Choose;
        }
    }

    fn refresh_entries(&mut self) {
        self.entries = self.folder.as_deref().map(measurement::list).unwrap_or_default();
    }

    fn chosen(&self, screens: &[Screen]) -> usize {
        let other = || {
            // Without a main screen, the first one is most likely the one of the user.
            if screens.iter().any(|s| s.main) { screens.iter().position(|s| !s.main) } else { screens.len().checked_sub(1) }
        };
        self.screen.filter(|i| *i < screens.len()).or_else(other).unwrap_or(0)
    }

    /// Patterns for a screen, with the choices of the user.
    fn settings(&self, screen: &Screen) -> PatternSettings {
        let mut settings = PatternSettings { min_stripe: if self.wide { WIDE_STRIPE } else { STRIPE }, ..Default::default() };
        if self.slow {
            settings.step_seconds = 1.0;
        }
        if screen.width > 0 {
            (settings.width, settings.height) = (screen.width, screen.height);
        }
        settings
    }

    fn project(&mut self, ctx: &egui::Context, purpose: Purpose, screens: &[Screen]) {
        if !self.others_are_black(purpose, screens) {
            return;
        }
        let index = self.chosen(screens);
        let Some(screen) = screens.get(index) else { return };
        let settings = self.settings(screen);
        (self.failure, self.stopped, self.filmed) = (None, None, false);
        if matches!(purpose, Purpose::Film | Purpose::Measure) {
            self.job = None;
            self.projected = Some((screen.name.clone(), settings));
            self.origin = (self.project.clone(), self.generation);
        }
        self.projection = Some(Projection::new(ctx, purpose, settings, screens, index, self.detect, self.stage.clone()));
    }

    /// Shows the projection and follows it.
    fn follow_projection(&mut self, ctx: &egui::Context, outcome: &mut Outcome) {
        let Some(projection) = &mut self.projection else { return };
        let event = projection.show(ctx);
        let (purpose, settings) = (projection.purpose(), projection.settings());
        outcome.performance_asked = projection.performance_asked;
        match event {
            None => {}
            Some(Event::Ready(_)) => {
                if let (Purpose::Film | Purpose::Measure, Some((_, projected))) = (purpose, &mut self.projected) {
                    *projected = settings;
                }
                if purpose == Purpose::Measure
                    && let Some(watched) = &self.watched
                {
                    let (camera, stage) = (watched.camera.clone(), self.stage.clone());
                    self.measure(ctx, true, move |watch| live::measure(&camera, &stage, &settings, watch));
                }
            }
            Some(Event::Finished) => {
                self.projection = None;
                self.filmed = true;
            }
            Some(Event::Stopped(why)) => {
                self.stop(why);
                if why != Stop::Asked && !self.open {
                    outcome.notices.push(why.text());
                }
            }
        }
    }

    /// Runs a measure on a thread; its result comes back in [`Self::poll`].
    fn measure(&mut self, ctx: &egui::Context, live: bool, work: impl FnOnce(&Watch) -> Result<Measured, Failure> + Send + 'static) {
        let output = self.projected.as_ref().map(|(name, _)| name.clone()).unwrap_or_default();
        (self.failure, self.stopped, self.filmed) = (None, None, false);
        let (project, generation) = self.origin.clone();
        let job = Job::start(ctx, move |watch| {
            let Measured { map, photo } = work(watch)?;
            let mut review = Review::new(Measurement { name: String::new(), created: measurement::now(), output, map, photo });
            (review.project, review.generation) = (project, generation);
            Ok(review)
        });
        match job {
            Ok(job) => self.job = Some((job, live)),
            Err(e) => self.failure = Some(Failure::Source(e)),
        }
    }

    /// Reads a video, with the patterns of the last projection, or those chosen in the window.
    fn read_video(&mut self, ctx: &egui::Context, screens: &[Screen], path: PathBuf, received: Option<ReceivedVideo>) {
        // The video of the phone belongs to the project it was projected for.
        if received.is_none() || self.projected.is_none() {
            self.origin = (self.project.clone(), self.generation);
        }
        if self.projected.is_none()
            && let Some(screen) = screens.get(self.chosen(screens))
        {
            self.projected = Some((screen.name.clone(), self.settings(screen)));
        }
        let Some((_, settings)) = self.projected.clone() else { return };
        self.step = Step::Measure;
        self.measure(ctx, false, move |watch| {
            // The video of the phone is deleted once read.
            let _received = received;
            film::measure(&path, &settings, watch)
        });
    }

    fn show_result(&mut self, review: Review, saved: bool) {
        self.set_aside(saved);
        self.name = review.measurement.name.clone();
        if self.name.is_empty() {
            self.name = self.free_name();
        }
        (self.saved, self.replace, self.message, self.failure) = (saved, false, None, None);
        self.review = Some(review);
        self.step = Step::Check;
    }

    /// First "Measure N" that is not taken.
    fn free_name(&self) -> String {
        let taken = |name: &String| self.entries.iter().any(|e| e.name.to_lowercase() == name.to_lowercase()) || self.kept_name(name);
        (1..).map(|n| t!("calibration.check.default_name", n = n)).find(|name| !taken(name)).unwrap_or_default()
    }

    fn save(&mut self, ctx: &egui::Context, replace: bool) {
        let (Some(folder), Some(review)) = (self.folder.clone(), &mut self.review) else { return };
        // The thread and the window share it: only its name changes here.
        let measurement = Arc::make_mut(&mut review.measurement);
        measurement.name = self.name.trim().to_string();
        let measurement = review.measurement.clone();
        (self.replace, self.message) = (false, None);
        self.saving_of = Some(measurement.clone());
        match Job::start(ctx, move |_| measurement::save(&folder, &measurement, replace)) {
            Ok(job) => self.saving = Some(job),
            Err(e) => self.message = Some((false, e)),
        }
    }

    fn read_entry(&mut self, ctx: &egui::Context, path: PathBuf) {
        (self.message, self.abandoned) = (None, None);
        match Job::start(ctx, move |_| measurement::load(&path).map(Review::new)) {
            Ok(job) => self.reading = Some(job),
            Err(e) => self.message = Some((false, e)),
        }
    }

    /// Answers of the threads.
    fn poll(&mut self, ctx: &egui::Context, screens: &[Screen], outcome: &mut Outcome) {
        if let Some(Ok(warning)) = self.recovery.as_ref().map(Receiver::try_recv) {
            outcome.notices.push(warning);
        }
        if let Some(answer) = self.job.as_ref().and_then(|(job, _)| job.poll()) {
            let live = self.job.take().is_some_and(|(_, live)| live);
            if live {
                self.projection = None;
            }
            match answer {
                Some(Ok(review)) => {
                    if let Some(review) = self.series_result(ctx, review) {
                        self.show_result(review, false);
                    }
                }
                Some(Err(Failure::Cancelled)) => {}
                Some(Err(failure)) => self.failure = Some(failure),
                None => self.failure = Some(Failure::Source(t!("calibration.error.crashed"))),
            }
        }
        if let Some(answer) = self.saving.as_ref().and_then(Job::poll) {
            self.saving = None;
            match answer {
                answer if self.saved_aside(&answer) => {}
                Some(Ok(path)) => {
                    self.saved = true;
                    self.message = Some((true, t!("calibration.check.saved", path = measurement::relative(&path))));
                    self.refresh_entries();
                }
                Some(Err(SaveError::Exists)) => self.replace = true,
                Some(Err(SaveError::Name)) => self.message = Some((false, t!("calibration.error.name"))),
                Some(Err(SaveError::Failed(e))) => self.message = Some((false, t!("calibration.error.save", e = e))),
                None => self.message = Some((false, t!("calibration.error.crashed"))),
            }
        }
        if let Some(answer) = self.reading.as_ref().and_then(Job::poll) {
            self.reading = None;
            match answer {
                Some(Ok(review)) => self.show_result(review, true),
                Some(Err(e)) => self.message = Some((false, e)),
                None => self.message = Some((false, t!("calibration.error.crashed"))),
            }
        }
        if let Some(phone) = &mut self.phone
            && let Some(video) = phone.poll(ctx, &mut outcome.notices)
        {
            self.projection = None;
            self.receive_video(ctx, screens, video);
        }
        if let Some(answer) = self.browse.as_ref().and_then(Pending::poll) {
            self.browse = None;
            match answer {
                file_dialogs::Outcome::Chosen(path) => self.video = path.display().to_string(),
                file_dialogs::Outcome::Cancelled => {}
                file_dialogs::Outcome::Unavailable => outcome.notices.push(file_dialogs::unavailable_message()),
            }
        }
    }

    fn browse(&mut self) {
        let request = Request::new(t!("calibration.measure.browse_title"))
            .directory(file_dialogs::default_directory(self.folder.as_deref(), dirs::video_dir()))
            .filter(t!("calibration.measure.browse_filter"), VIDEOS);
        self.browse = Some(file_dialogs::open_file(request));
    }

    /// Whole calibration, for this frame. `locked`: the performance view is on, nothing may be
    /// projected nor shown.
    pub fn frame(&mut self, ctx: &egui::Context, locked: bool, project: Option<&Path>, screens: &[Screen]) -> Outcome {
        let mut outcome = Outcome::default();
        self.project = project.map(Path::to_path_buf);
        let folder = project.and_then(measurement::folder);
        if folder != self.folder {
            self.folder = folder;
            self.message = None;
            self.refresh_entries();
        }
        self.poll(ctx, screens, &mut outcome);
        if locked {
            if self.projecting() {
                self.stop(Stop::Asked);
            }
            self.watched = None;
            return outcome;
        }
        if self.open {
            self.follow_source(ctx);
            let title = t!("calibration.title");
            let shown = theme::Floating::new("calibration", title).width(theme::WINDOW_WIDTH_WIDE).show(ctx, |ui| self.steps(ui, screens));
            if shown.closed {
                self.close();
            }
            self.view_question(ctx);
            self.discard_question(ctx);
            self.read_pending_video(ctx, screens);
        }
        self.follow_projection(ctx, &mut outcome);
        self.follow_series(ctx, screens);
        if outcome.performance_asked && self.projecting() {
            self.stop(Stop::Asked);
        }
        outcome
    }

    /// Opens what the step needs, and closes the rest.
    fn follow_source(&mut self, ctx: &egui::Context) {
        let live_job = self.job.as_ref().is_some_and(|(_, live)| *live);
        let framing = matches!(self.step, Step::Frame | Step::Measure);
        if self.source == Source::Camera && (framing || (self.step == Step::Check && !self.saved) || live_job) {
            let name = self.watched.as_ref().map(|w| w.name.clone()).or_else(|| camera::device_list().first().map(|d| d.name.clone()));
            match (&mut self.watched, name) {
                (Some(watched), _) => watched.refresh(ctx),
                (None, Some(name)) => self.watched = Some(Watched::open(name, None)),
                (None, None) => ctx.request_repaint_after(Duration::from_millis(300)),
            }
        } else {
            self.watched = None;
        }
        // The network and the page stay from one step to the next: the phone keeps its address.
        if self.source == Source::Phone && framing {
            if self.phone.is_none() {
                self.phone = Some(Phone::start(ctx));
            }
        } else if self.job.is_none() {
            self.close_phone();
        }
    }
}

/// Removes the network a crash would have left. Runs no command in the usual case.
fn recover(hotspots: &Manager) -> Option<Receiver<String>> {
    // Once per launch, whatever the number of windows built.
    static DONE: OnceLock<()> = OnceLock::new();
    DONE.set(()).ok()?;
    let (tell, news) = std::sync::mpsc::channel();
    let hotspots = hotspots.clone();
    let started = std::thread::Builder::new().name("projekt-hotspot-recovery".into()).spawn(move || {
        let warning = match hotspots.recover() {
            Ok(restored) => restored.and_then(|r| r.warning()),
            Err(e) => Some(e),
        };
        if let Some(warning) = warning {
            let _ = tell.send(warning);
        }
    });
    started.ok().map(|_| news)
}
