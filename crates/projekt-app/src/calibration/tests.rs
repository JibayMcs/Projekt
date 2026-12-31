//! The measure from end to end, on a simulated wall: through a camera, and through a video sent
//! by a phone.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use projekt_graph::structured_light::{CameraMap, PatternSettings, Refusal};
use projekt_video::camera::{self, Camera, FormatRequest};

use super::bench::{self, Scene};
use super::film::{Failure, Measured, Watch};
use super::live;
use super::projection::Stage;

const SCENE: Scene = Scene { camera: [480, 360] };
const SETTINGS: PatternSettings = PatternSettings { width: 640, height: 400, min_stripe: 8, step_seconds: 0.1 };

/// Stands for the window: shows what is asked, a little late. Stops with the stage.
fn screen(stage: &Arc<Stage>) {
    stage.open(SETTINGS);
    let stage = stage.clone();
    std::thread::spawn(move || {
        while stage.is_open() {
            let (number, slide) = stage.wanted();
            std::thread::sleep(Duration::from_millis(8));
            stage.mark_shown(number, slide, Instant::now());
        }
    });
}

fn live_measure(name: &str, during: impl FnOnce(&Arc<Stage>, &AtomicBool) + Send) -> Result<Measured, Failure> {
    let stage = Arc::new(Stage::default());
    bench::install(name, SCENE, 60.0, stage.clone());
    screen(&stage);
    // By its exact name: the camera of the user is never opened.
    let camera = Camera::open(name.into(), FormatRequest::default(), None);
    let cancel = AtomicBool::new(false);
    let result = std::thread::scope(|threads| {
        threads.spawn(|| during(&stage, &cancel));
        live::measure(&camera, &stage, &SETTINGS, &Watch { cancel: &cancel, progress: &|_| {} })
    });
    stage.close();
    camera::remove_virtual_device(name);
    result
}

/// Mean and largest distance to the truth, in projector pixels.
fn errors(map: &CameraMap) -> (f64, f64) {
    let (mut sum, mut worst, mut count) = (0.0, 0.0f64, 0.0);
    for y in 0..map.height {
        for x in 0..map.width {
            if let Some(p) = map.get(x, y) {
                let [u, v] = Scene::projected((x as f64 + 0.5) / map.width as f64, (y as f64 + 0.5) / map.height as f64);
                let error = (f64::from(p[0]) - u * f64::from(SETTINGS.width)).hypot(f64::from(p[1]) - v * f64::from(SETTINGS.height));
                (sum, worst, count) = (sum + error, worst.max(error), count + 1.0);
            }
        }
    }
    (sum / count, worst)
}

/// The film of the projection, encoded like the one of a phone.
#[cfg(feature = "video")]
pub(super) fn write_video(path: &std::path::Path, scene: Scene, settings: &PatternSettings) {
    use super::projection::Slide;
    use projekt_video::export::{Codec, EncodeSettings, open_sink};
    let [width, height] = scene.camera;
    let fps = 30;
    let encode = EncodeSettings { path: path.into(), codec: Codec::Auto, width, height, fps, bitrate_mbps: 12.0, audio: false, fragmented: false };
    let mut sink = open_sink(&encode).unwrap();
    let mut last: Option<(Slide, Vec<u8>)> = None;
    for frame in 0..((settings.duration() + 3.0) * f64::from(fps)) as i64 {
        let time = frame as f64 / f64::from(fps) - 1.51;
        let slide = settings.pattern_at(time).map_or(Slide::Black, Slide::Pattern);
        if last.as_ref().is_none_or(|(s, _)| *s != slide) {
            last = Some((slide, scene.film(slide, settings).iter().flat_map(|v| [*v, *v, *v, 255]).collect()));
        }
        sink.video(&last.as_ref().unwrap().1, frame).unwrap();
    }
    sink.finish().unwrap();
}

/// Sends a video to the page of the phone, on this machine only, and gives it back as received.
#[cfg(feature = "video")]
fn through_the_phone(folder: &std::path::Path, video: &std::path::Path) -> crate::phone_link::storage::ReceivedVideo {
    use crate::phone_link::server::{PhoneServer, Settings};
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, TcpStream};
    let settings = Settings { listen: Ipv4Addr::LOCALHOST, port: Some(0), folder: folder.join("received"), ..Default::default() };
    let server = PhoneServer::start(settings, || ()).unwrap();
    let url = server.url(Ipv4Addr::LOCALHOST);
    let path = url.rsplit_once('/').unwrap().1;
    let bytes = std::fs::read(video).unwrap();
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, server.port())).unwrap();
    write!(stream, "POST /{path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Length: {}\r\n\r\n", server.port(), bytes.len()).unwrap();
    stream.write_all(&bytes).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    server.take_video().unwrap()
}

#[cfg(feature = "video")]
#[test]
fn a_video_and_a_camera_give_the_same_measurement() {
    let folder = super::measurement::tests::temporary("end-to-end");
    let video = folder.join("film.mp4");
    // A phone films 30 frames per second: three frames for each image at least.
    let filmed = PatternSettings { step_seconds: 0.2, ..SETTINGS };
    write_video(&video, SCENE, &filmed);
    let received = through_the_phone(&folder, &video);
    let progress = std::cell::Cell::new(0.0f32);
    let watch = Watch {
        cancel: &AtomicBool::new(false),
        progress: &|p| {
            assert!(p >= progress.get() - 1e-6 && p <= 1.0);
            progress.set(p);
        },
    };
    let from_video = super::film::measure(received.path(), &filmed, &watch).unwrap();
    assert!(progress.get() > 0.9);
    let from_camera = live_measure("calibration end to end", |_, _| ()).unwrap();

    for (source, measured) in [("video", &from_video), ("camera", &from_camera)] {
        let (mean, worst) = errors(&measured.map);
        println!("{source}: mean error {mean:.3} px, worst {worst:.2} px, {:?}", measured.map.stats);
        assert!(mean < 0.8 && worst < 6.0, "{source}: {mean} {worst}");
        assert!(measured.map.stats.lit_coverage > 0.95 && measured.map.stats.projector_coverage > 0.9);
        assert_eq!([measured.photo.width, measured.photo.height], [480, 360]);
    }
    // The same places, at the same positions.
    let (a, b) = (&from_video.map, &from_camera.map);
    assert_eq!((a.width, a.height, a.projector), (b.width, b.height, b.projector));
    let (mut both, mut either, mut apart, mut worst) = (0.0, 0.0, 0.0, 0.0f64);
    for y in 0..a.height {
        for x in 0..a.width {
            let (p, q) = (a.get(x, y), b.get(x, y));
            either += f64::from(u8::from(p.is_some() || q.is_some()));
            if let (Some(p), Some(q)) = (p, q) {
                let distance = f64::from((p[0] - q[0]).hypot(p[1] - q[1]));
                (both, apart, worst) = (both + 1.0, apart + distance, worst.max(distance));
            }
        }
    }
    println!("both {both}, either {either}, mean difference {:.3} px, worst {worst:.2} px", apart / both);
    assert!(both / either > 0.95 && apart / both < 0.5, "{} {}", both / either, apart / both);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn stopping_the_projection_or_the_measure_ends_the_thread_at_once() {
    let stopped = |during: fn(&Arc<Stage>, &AtomicBool)| {
        let start = Instant::now();
        assert!(matches!(live_measure("calibration stopped", during), Err(Failure::Cancelled)));
        assert!(start.elapsed() < Duration::from_secs(3));
    };
    stopped(|stage, _| {
        std::thread::sleep(Duration::from_millis(400));
        stage.close();
    });
    stopped(|_, cancel| {
        std::thread::sleep(Duration::from_millis(400));
        cancel.store(true, Ordering::Relaxed);
    });
}

#[test]
fn an_unplugged_camera_is_told() {
    let result = live_measure("calibration unplugged", |_, _| {
        std::thread::sleep(Duration::from_millis(600));
        camera::remove_virtual_device("calibration unplugged");
    });
    assert!(matches!(result, Err(Failure::Source(_))), "{:?}", result.err());
}

#[test]
fn a_camera_that_sees_nothing_is_told() {
    let name = "calibration blind";
    let stage = Arc::new(Stage::default());
    // It films another stage, where nothing is projected.
    bench::install(name, SCENE, 60.0, Arc::default());
    screen(&stage);
    let camera = Camera::open(name.into(), FormatRequest::default(), None);
    let watch = Watch { cancel: &AtomicBool::new(false), progress: &|_| {} };
    let result = live::measure(&camera, &stage, &SETTINGS, &watch);
    stage.close();
    camera::remove_virtual_device(name);
    assert_eq!(result.err(), Some(Failure::Refused(Refusal::NothingSeen)));
}

/// Makes the video of `scripts/gui-test/audit/windows/calibration-file.scenario`:
/// `PROJEKT_CALIBRATION_VIDEO=film.mp4 cargo test -p projekt-app makes_the_video -- --ignored`.
#[cfg(feature = "video")]
#[test]
#[ignore = "writes a fixture"]
fn makes_the_video_of_the_interface_test() {
    let path = std::env::var_os("PROJEKT_CALIBRATION_VIDEO").expect("PROJEKT_CALIBRATION_VIDEO");
    let settings = PatternSettings { width: 1280, height: 720, ..Default::default() };
    write_video(path.as_ref(), Scene { camera: [640, 480] }, &settings);
}

// ---- the assistant, without a window ---------------------------------------------------------

/// The assistant drawn without any window system: the projection is embedded in the interface, at
/// the size of the screen.
struct Bench {
    ctx: egui::Context,
    calibration: super::Calibration,
    project: std::path::PathBuf,
    screens: Vec<crate::screens::Screen>,
    camera: String,
    time: Instant,
}

fn projector() -> crate::screens::Screen {
    crate::screens::Screen { name: "PROJECTOR".into(), width: SETTINGS.width, height: SETTINGS.height, x: 0, y: 0, main: false }
}

impl Bench {
    fn new(name: &str) -> Self {
        // The assistant opens the first camera it finds: never one of this machine.
        camera::set_hardware_enabled(false);
        let folder = super::measurement::tests::temporary(name);
        let mut calibration = super::Calibration::new(&folder.join("config"));
        calibration.detect = || vec![projector()];
        calibration.open = true;
        calibration.source = super::Source::Camera;
        let camera = format!("calibration {name}");
        bench::install(&camera, SCENE, 60.0, calibration.stage.clone());
        calibration.watched = Some(super::Watched::open(camera.clone(), None));
        calibration.step = super::Step::Measure;
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        Self { ctx, calibration, project: folder.join("show.projekt"), screens: vec![projector()], camera, time: Instant::now() }
    }

    fn frame(&mut self, locked: bool, key: Option<egui::Key>) -> super::Outcome {
        let size = egui::vec2(SETTINGS.width as f32, SETTINGS.height as f32);
        let events = key.map(|key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE });
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            time: Some(self.time.elapsed().as_secs_f64()),
            events: events.into_iter().collect(),
            ..Default::default()
        };
        let mut outcome = super::Outcome::default();
        let (ctx, calibration) = (self.ctx.clone(), &mut self.calibration);
        let mut output = ctx.run_ui(input, |ui| {
            calibration.escape(ui.ctx());
            outcome = calibration.frame(ui.ctx(), locked, Some(&self.project), &self.screens);
        });
        // No graphics card here.
        output.textures_delta.clear();
        std::thread::sleep(Duration::from_millis(8));
        outcome
    }

    /// Draws until `done`, or fails.
    fn until(&mut self, what: &str, done: impl Fn(&super::Calibration) -> bool) {
        let start = Instant::now();
        while !done(&self.calibration) {
            assert!(start.elapsed() < Duration::from_secs(60), "{what}: {:?} {:?}", self.calibration.failure, self.calibration.stopped);
            self.frame(false, None);
        }
    }

    fn launch(&mut self, purpose: super::Purpose) {
        let (ctx, screens) = (self.ctx.clone(), self.screens.clone());
        self.calibration.project(&ctx, purpose, &screens);
        self.until("on screen", |c| c.stage.on_screen().is_some());
    }

    /// Nothing covers the show any more, and nothing goes on behind it.
    fn assert_show_is_back(&self) {
        assert!(!self.calibration.projecting() && !self.calibration.stage.is_open());
        assert!(self.calibration.job.is_none());
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        camera::remove_virtual_device(&self.camera);
        let _ = std::fs::remove_dir_all(self.project.parent().unwrap());
    }
}

#[test]
fn a_measurement_is_made_saved_and_read_again_when_the_project_opens() {
    let mut bench = Bench::new("assistant");
    bench.launch(super::Purpose::Measure);
    bench.until("measured", |c| c.review.is_some() || c.failure.is_some());
    assert_eq!(bench.calibration.failure, None);
    bench.assert_show_is_back();
    assert!(bench.calibration.step == super::Step::Check && !bench.calibration.saved);
    let measured = bench.calibration.review.as_ref().unwrap().measurement.clone();
    assert!(bench.calibration.review.as_ref().unwrap().marks.iter().all(Option::is_some));
    let ctx = bench.ctx.clone();
    bench.calibration.name = "Wall".into();
    bench.calibration.save(&ctx, false);
    bench.until("saved", |c| c.saved);
    // The same name again: asked, then nothing changes without an answer.
    bench.calibration.saved = false;
    bench.calibration.save(&ctx, false);
    bench.until("asked", |c| c.replace);

    // Projekt starts again on the same project.
    let mut again = super::Calibration::new(&bench.project.with_file_name("config"));
    again.open = true;
    std::mem::swap(&mut bench.calibration, &mut again);
    bench.frame(false, None);
    let entries = bench.calibration.entries.clone();
    assert_eq!(entries.iter().map(|e| (e.name.as_str(), e.output.as_str())).collect::<Vec<_>>(), [("Wall", "PROJECTOR")]);
    bench.calibration.read_entry(&ctx, entries[0].path.clone());
    bench.until("read", |c| c.review.is_some());
    assert!(bench.calibration.saved && bench.calibration.step == super::Step::Check);
    super::measurement::tests::assert_same(&bench.calibration.review.as_ref().unwrap().measurement.map, &measured.map, 0.01);
}

#[test]
fn the_show_comes_back_whatever_ends_the_projection() {
    use super::{Purpose, Stop};
    let mut bench = Bench::new("stops");
    for purpose in [Purpose::Framing, Purpose::Film, Purpose::Measure] {
        bench.launch(purpose);
        bench.frame(false, Some(egui::Key::Escape));
        bench.assert_show_is_back();
        // The performance view locks everything.
        bench.launch(purpose);
        bench.frame(true, None);
        bench.assert_show_is_back();
        // The assistant is closed.
        bench.launch(purpose);
        bench.calibration.close();
        bench.assert_show_is_back();
        (bench.calibration.open, bench.calibration.step) = (true, super::Step::Measure);
        bench.calibration.watched = Some(super::Watched::open(bench.camera.clone(), None));
        // The screen is unplugged.
        bench.calibration.detect = || vec![crate::screens::Screen { name: "OTHER".into(), ..projector() }];
        let (ctx, screens) = (bench.ctx.clone(), bench.screens.clone());
        bench.calibration.project(&ctx, purpose, &screens);
        bench.until("unplugged", |c| !c.projecting());
        assert_eq!(bench.calibration.stopped, Some(Stop::ScreenLost));
        bench.assert_show_is_back();
        bench.calibration.detect = || vec![projector()];
    }
    // The camera fails in the middle of the measure.
    bench.until("camera", |c| c.watched.as_ref().is_some_and(|w| w.texture.is_some()));
    bench.launch(Purpose::Measure);
    camera::remove_virtual_device(&bench.camera);
    bench.until("camera lost", |c| c.failure.is_some());
    bench.assert_show_is_back();
}

#[test]
fn the_patterns_have_no_way_to_the_shared_outputs_nor_to_the_exports() {
    // They are only drawn in a window of the interface: nothing here knows the engine, the graph
    // being edited, the shared outputs or the writer of the exports.
    let sources = [
        include_str!("../calibration.rs"),
        include_str!("projection.rs"),
        include_str!("live.rs"),
        include_str!("film.rs"),
        include_str!("steps.rs"),
        include_str!("review.rs"),
        include_str!("phone.rs"),
    ];
    for source in sources {
        for word in ["projekt_engine", "projekt_graph::Graph", "History", "history", "video::export", "wgpu"] {
            assert!(!source.contains(word), "{word}");
        }
    }
}

// ---- measurements that are in no file --------------------------------------------------------

#[test]
fn viewing_a_saved_measurement_never_drops_an_unsaved_one() {
    let mut bench = Bench::new("view-unsaved");
    bench.calibration.watched = None;
    bench.calibration.source = super::Source::File;
    bench.frame(false, None);
    let ctx = bench.ctx.clone();
    bench.calibration.measured_for_test();
    bench.calibration.name = "Old".into();
    bench.calibration.save(&ctx, false);
    bench.until("saved", |c| c.saved);
    bench.calibration.measured_for_test();
    let unsaved = bench.calibration.review.as_ref().unwrap().measurement.clone();
    let path = bench.calibration.entries[0].path.clone();
    bench.calibration.step = super::Step::Choose;

    bench.calibration.view(&ctx, path.clone());
    assert!(bench.calibration.ask_view.is_some() && bench.calibration.reading.is_none(), "asked first");
    bench.frame(false, Some(egui::Key::Escape));
    assert!(Arc::ptr_eq(&bench.calibration.review.as_ref().unwrap().measurement, &unsaved) && !bench.calibration.saved);

    // Read without having been asked, for instance a measure ending meanwhile: nothing is lost.
    bench.calibration.read_entry(&ctx, path);
    bench.until("read", |c| c.saved);
    assert!(bench.calibration.unsaved());
    bench.calibration.resume_unsaved();
    assert!(Arc::ptr_eq(&bench.calibration.review.as_ref().unwrap().measurement, &unsaved) && !bench.calibration.saved);
}

#[test]
fn measuring_again_keeps_the_unsaved_measurement_until_it_is_saved() {
    let mut bench = Bench::new("measure-again");
    bench.calibration.watched = None;
    bench.calibration.source = super::Source::File;
    bench.frame(false, None);
    let ctx = bench.ctx.clone();
    bench.calibration.measured_for_test();
    let first = bench.calibration.review.as_ref().unwrap().measurement.clone();
    let first_name = bench.calibration.name.clone();
    bench.calibration.measured_for_test();
    assert_ne!(bench.calibration.name, first_name, "both can be saved");

    // The new one is saved: the old one is still there.
    bench.calibration.save(&ctx, false);
    bench.until("saved", |c| c.saved);
    assert!(bench.calibration.unsaved());
    bench.calibration.resume_unsaved();
    assert!(Arc::ptr_eq(&bench.calibration.review.as_ref().unwrap().measurement, &first));
    assert_eq!(bench.calibration.name, first_name);
    bench.calibration.save(&ctx, false);
    bench.until("saved", |c| c.saved);
    assert!(!bench.calibration.unsaved());
    assert_eq!(bench.calibration.entries.len(), 2);
}

#[test]
fn a_measurement_made_for_another_project_is_told_before_being_saved() {
    let mut bench = Bench::new("other-project");
    bench.calibration.watched = None;
    bench.calibration.source = super::Source::File;
    bench.frame(false, None);
    bench.calibration.measured_for_test();
    assert_eq!(bench.calibration.made_for_another(), None);
    // The same file opened again is the same project.
    bench.calibration.project_replaced();
    assert_eq!(bench.calibration.made_for_another(), None);
    let first = bench.project.clone();
    bench.project = first.with_file_name("elsewhere").join("other.projekt");
    bench.calibration.project_replaced();
    bench.frame(false, None);
    assert_eq!(bench.calibration.made_for_another().as_deref(), Some("show.projekt"));
    bench.project = first;
    bench.frame(false, None);
}

#[test]
fn the_limit_of_unsaved_measurements_refuses_a_new_measure_and_drops_none_but_the_discarded() {
    use super::unsaved::MAX_UNSAVED;
    let mut bench = Bench::new("unsaved-limit");
    bench.calibration.watched = None;
    bench.calibration.source = super::Source::File;
    bench.frame(false, None);
    let ctx = bench.ctx.clone();
    for _ in 0..MAX_UNSAVED {
        bench.calibration.measured_for_test();
    }
    assert_eq!(bench.calibration.unsaved_count(), MAX_UNSAVED);
    assert!(!bench.calibration.may_start_measure(), "refused at the limit, before any projection");

    // Saving one frees its place; the others stay where they are.
    bench.calibration.name = "Limit".into();
    bench.calibration.save(&ctx, false);
    bench.until("saved", |c| c.saved);
    assert_eq!(bench.calibration.unsaved_count(), MAX_UNSAVED - 1);
    assert!(bench.calibration.may_start_measure());

    // One more, then discarded on purpose: only that one goes.
    bench.calibration.measured_for_test();
    assert!(!bench.calibration.may_start_measure());
    let fifth = bench.calibration.review.as_ref().unwrap().measurement.clone();
    let kept_before = bench.calibration.kept.len();
    bench.calibration.ask_discard();
    bench.calibration.discard_shown();
    assert!(!bench.calibration.kept.iter().any(|(r, _)| Arc::ptr_eq(&r.measurement, &fifth)), "the discarded one is gone");
    assert_eq!(bench.calibration.kept.len(), kept_before - 1, "the next one set aside is shown");
    assert_eq!(bench.calibration.unsaved_count(), MAX_UNSAVED - 1);
    assert!(bench.calibration.may_start_measure());
}

#[test]
fn at_the_limit_the_measure_step_leads_back_to_the_unsaved_measurement() {
    use super::unsaved::MAX_UNSAVED;
    let mut bench = Bench::new("unsaved-back");
    bench.calibration.watched = None;
    bench.calibration.source = super::Source::File;
    bench.frame(false, None);
    for _ in 0..MAX_UNSAVED {
        bench.calibration.measured_for_test();
    }
    bench.calibration.step = super::Step::Measure;
    assert!(!bench.calibration.may_start_measure());
    // The button under the limit message: the measurement shown is opened in the check step.
    bench.calibration.resume_unsaved();
    assert_eq!(bench.calibration.step, super::Step::Check);
    assert!(bench.calibration.review.is_some() && !bench.calibration.saved);
    assert_eq!(bench.calibration.unsaved_count(), MAX_UNSAVED);
}

#[test]
fn the_discard_question_closes_when_another_measurement_takes_the_shown_place() {
    let mut bench = Bench::new("discard-question");
    bench.calibration.watched = None;
    bench.calibration.source = super::Source::File;
    bench.frame(false, None);
    bench.calibration.measured_for_test();
    let first = bench.calibration.review.as_ref().unwrap().measurement.clone();
    bench.calibration.ask_discard();
    bench.frame(false, None);
    assert!(bench.calibration.discarding.is_some(), "still asked about the same measurement");

    // Another one takes the place while the question is open: the first one is set aside, and the
    // question is closed, so that nothing shown later can be discarded by that answer.
    bench.calibration.measured_for_test();
    let second = bench.calibration.review.as_ref().unwrap().measurement.clone();
    bench.frame(false, None);
    assert!(bench.calibration.discarding.is_none(), "the question about the first one is closed");
    assert!(Arc::ptr_eq(&bench.calibration.review.as_ref().unwrap().measurement, &second), "the second one is still shown");
    assert!(bench.calibration.kept.iter().any(|(r, _)| Arc::ptr_eq(&r.measurement, &first)), "the first one is kept, not discarded");
}
