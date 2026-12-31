//! The result seen by the camera, on images drawn by the graphics card, then the window and the
//! series of measures.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use projekt_engine::Engine;
use projekt_graph::camera_warp::{self, Frame, Light};
use projekt_graph::structured_light::{CameraMap, MapStats, PixelState};
use projekt_graph::{Command, Graph, History, NodeId, ParamValue};
use projekt_video::camera;

use super::super::bench::{self, Scene};
use super::super::measurement::{self, Measurement, Photo};
use super::super::projection::Purpose;
use super::super::review::Review;
use super::super::{Calibration, Source, Step, Watched};
use super::{Straighten, files, series, view};
use crate::screens::Screen;

const PROJECTOR: [u32; 2] = [1280, 720];
const GAMMA: f64 = 2.2;

fn temporary(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("projekt-straighten-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// Projectors side by side on a curved wall, each rolled its own way: middle on the photo, angle in
/// degrees, and how much the curve shifts its image.
type Wall = &'static [(f64, f64, f64)];
const ONE: Wall = &[(0.5, 4.0, 0.25)];
const TWO: Wall = &[(0.34, 6.0, 0.2), (0.66, -5.0, -0.15)];
const THREE: Wall = &[(0.27, 6.0, 0.2), (0.5, -7.0, 0.05), (0.73, 5.0, -0.15)];

/// Projector pixel that lights a point of the photo (0 to 1).
fn truth((middle, angle, curve): (f64, f64, f64), x: f64, y: f64) -> [f64; 2] {
    let (sin, cos) = angle.to_radians().sin_cos();
    let depth = 1.0 + 0.1 * (x - 0.5) + 0.06 * (y - 0.5);
    let (a, b) = ((x + curve * (x - 0.5).powi(2) - middle) * 4.0 / 3.0, y - 0.5);
    let (a, b) = ((a * cos - b * sin) / depth, (a * sin + b * cos) / depth);
    let width = f64::from(PROJECTOR[0]);
    [width * (0.5 + 1.15 * a), f64::from(PROJECTOR[1]) / 2.0 + width * 1.15 * b]
}

fn is_lit(p: [f64; 2]) -> bool {
    (0..2).all(|k| (0.0..f64::from(PROJECTOR[k])).contains(&p[k]))
}

/// The measurement of a projector of the wall, and its photo.
fn measured(wall: Wall, n: usize, [width, height]: [usize; 2], shift: f64) -> Measurement {
    let (mut states, mut positions, mut rgb) = (Vec::new(), Vec::new(), Vec::new());
    for i in 0..width * height {
        let (x, y) = (((i % width) as f64 + 0.5 + shift) / width as f64, ((i / width) as f64 + 0.5) / height as f64);
        let p = truth(wall[n], x, y);
        states.push(if is_lit(p) { PixelState::Interpolated } else { PixelState::Unlit });
        // A reading is off by a fraction of a pixel.
        positions.push([0, 1].map(|k| (p[k] + 0.2 * ((i * (7 + k)) as f64 * 0.618).sin()) as f32));
        let row = (y * 14.0) as usize;
        let mortar = (y * 14.0).fract() < 0.08 || ((x * 10.0 + (row % 2) as f64 * 0.5).fract()) < 0.04;
        let paint = if mortar { 0.7 } else { 0.95 };
        let light = 26.0 + if is_lit(p) { 165.0 } else { 0.0 };
        rgb.extend([1.0, 0.96, 0.9].map(|c| (light * paint * c) as u8));
    }
    let reliable = states.iter().filter(|s| s.is_reliable()).count();
    let stats = MapStats {
        reliable,
        interpolated: reliable,
        image_coverage: reliable as f64 / (width * height) as f64,
        lit_coverage: 0.99,
        projector_coverage: 0.95,
        estimated_error: 0.4,
        motion: 0.05,
    };
    let map = CameraMap::from_parts([width, height], PROJECTOR, 4, stats, states, positions).unwrap();
    Measurement { name: format!("Mur {}", n + 1), created: 1_798_600_000, output: format!("HDMI-{}", n + 1), map, photo: Photo { width, height, rgb } }
}

/// Squares of the checkerboard, across and down.
const SQUARES: [usize; 2] = [16, 9];

/// A project with a checkerboard, saved in `folder`.
fn checkerboard(folder: &Path) -> (History, NodeId) {
    let board = image::GrayImage::from_fn(1920, 1080, |x, y| image::Luma([if (x / 120 + y / 120) % 2 == 0 { 255 } else { 0 }]));
    board.save(folder.join("board.png")).unwrap();
    let mut h = History::new(Graph::new());
    let source = h.apply(Command::AddNode { kind: "texture.image".into(), position: [0.0; 2], name: None }).unwrap().created.unwrap();
    h.apply(Command::SetParam { node: source, param: "file".into(), value: ParamValue::Text("board.png".into()) }).unwrap();
    (h, source)
}

/// What the camera sees of the checkerboard: how far from an edge of a square it is still wrong,
/// in camera pixels, and the lights of the white squares (lowest, highest).
fn seen(engine: &Engine, h: &History, wall: Wall, frame: &Frame, camera: [usize; 2], name: &str) -> (f64, [f64; 2]) {
    let outputs: Vec<NodeId> = h.graph().nodes().filter(|n| n.kind == "output.screen").map(|n| n.id).collect();
    assert_eq!(outputs.len(), wall.len());
    let images: Vec<_> = outputs.iter().map(|o| engine.read_rgba8(*o).unwrap()).collect();
    assert!(images.iter().all(|i| [i.width(), i.height()] == PROJECTOR), "the pixels of the projector");
    let ([left, top], size) = (frame.corners[0], frame.size());
    let square = size[0] / SQUARES[0] as f64;
    let (mut wrong, mut lights) = (0.0f64, [f64::INFINITY, 0.0f64]);
    let mut view = image::GrayImage::new(camera[0] as u32, camera[1] as u32);
    for (x, y, pixel) in view.enumerate_pixels_mut() {
        let at = [f64::from(x) + 0.5, f64::from(y) + 0.5];
        let mut light = 0.0;
        for (projector, image) in wall.iter().zip(&images) {
            let p = truth(*projector, at[0] / camera[0] as f64, at[1] / camera[1] as f64);
            if !is_lit(p) {
                continue;
            }
            let from = p.map(|c| c - 0.5);
            let mut level = 0.0;
            for (dx, dy) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                let cell = [from[0].floor() + dx, from[1].floor() + dy];
                let i = [0, 1].map(|k| cell[k].clamp(0.0, f64::from(PROJECTOR[k]) - 1.0) as u32);
                let [r, _, _, a] = image.get_pixel(i[0], i[1]).0.map(|v| f64::from(v) / 255.0);
                level += (1.0 - (from[0] - cell[0]).abs()) * (1.0 - (from[1] - cell[1]).abs()) * r * a;
            }
            light += level.powf(GAMMA);
        }
        *pixel = image::Luma([((0.08 + 0.85 * light.min(1.1)).powf(1.0 / GAMMA) * 255.0).min(255.0) as u8]);
        let place = [(at[0] - left) / square, (at[1] - top) / square];
        if !(0..2).all(|k| (0.0..SQUARES[k] as f64).contains(&place[k])) {
            continue;
        }
        let white = (place[0] as usize + place[1] as usize).is_multiple_of(2);
        let edge = place.iter().map(|c| (c - c.round()).abs() * square).fold(f64::INFINITY, f64::min);
        if (light > 0.5) != white {
            wrong = wrong.max(edge);
        }
        if white && edge > 2.0 {
            lights = [lights[0].min(light), lights[1].max(light)];
        }
    }
    // To look at it: `PROJEKT_CALIBRATION_VIEWS=folder`.
    if let Some(folder) = std::env::var_os("PROJEKT_CALIBRATION_VIEWS") {
        view.save(Path::new(&folder).join(format!("{name}.png"))).unwrap();
    }
    (wrong, lights)
}

#[test]
fn the_checkerboard_looks_straight_and_even_from_the_camera() {
    let Ok(mut engine) = Engine::new_headless() else { return };
    let camera = [960, 720];
    for (name, wall) in [("one", ONE), ("two", TWO), ("three", THREE)] {
        let folder = temporary(name);
        let (mut h, source) = checkerboard(&folder);
        let measurements: Vec<Measurement> = (0..wall.len()).map(|n| measured(wall, n, camera, 0.0)).collect();
        let maps: Vec<&CameraMap> = measurements.iter().map(|m| &m.map).collect();
        let frame = camera_warp::largest_frame(&maps, 16.0 / 9.0).unwrap();
        let plan = camera_warp::plan(&maps, &frame, GAMMA as f32).unwrap();
        assert_eq!(plan.part(Light::Dark) + plan.part(Light::Unknown), 0.0);
        let masks: Vec<_> = plan.parts.iter().map(|p| p.mask.clone()).collect();
        let files = files::write(&folder.join(measurement::FOLDER), &masks).unwrap();
        assert!(files.iter().flatten().all(|f| f.starts_with("calibration/") && folder.join(f).is_file()));
        let outputs: Vec<_> = plan.parts.iter().zip(files).map(|(part, mask)| camera_warp::Output { part: part.clone(), mask, screen: 1 }).collect();
        let command = camera_warp::build(h.graph(), source, &outputs).unwrap();
        h.apply(command).unwrap();
        engine.set_project_folder(Some(&folder));
        engine.set_resolution(1920, 1080);
        let nodes: Vec<NodeId> = h.graph().nodes().map(|n| n.id).collect();
        engine.evaluate(h.graph(), 0.0, &nodes).unwrap();
        assert!(nodes.iter().all(|n| engine.error(*n).is_none() && engine.warning(*n).is_none()));
        let (wrong, lights) = seen(&engine, &h, wall, &frame, camera, name);
        println!("{name}: wrong up to {wrong:.2} px from an edge, white from {:.3} to {:.3}", lights[0], lights[1]);
        assert!(wrong < 1.0, "{name}: {wrong}");
        assert!(lights[0] > 0.96 && lights[1] < 1.04, "{name}: {lights:?}");
        std::fs::remove_dir_all(folder).unwrap();
    }
}

#[test]
fn no_file_is_ever_replaced() {
    let folder = temporary("files");
    let mask = |level| Some(camera_warp::Mask { width: 2, height: 1, levels: vec![level, 255] });
    let first = files::write(&folder, &[mask(10), None, mask(20)]).unwrap();
    assert!(first[1].is_none() && first[0] != first[2]);
    let path = |name: &Option<String>| folder.join(Path::new(name.as_ref().unwrap()).file_name().unwrap());
    let before = std::fs::read(path(&first[2])).unwrap();
    // Only one of the names is still taken: the whole set changes of number, and leaves nothing.
    std::fs::remove_file(path(&first[0])).unwrap();
    let second = files::write(&folder, &[mask(30), None, mask(40)]).unwrap();
    assert!(second[0] != first[0] && second[2] != first[2]);
    assert_eq!(std::fs::read(path(&first[2])).unwrap(), before);
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 3);
    assert_eq!(image::open(path(&second[0])).unwrap().into_luma8().into_raw(), [30, 255]);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn the_frame_keeps_its_proportions_and_stays_on_the_photo() {
    let camera = [800, 600];
    let frame = Frame::rectangle([200.0, 200.0], [320.0, 180.0]);
    let aspect = 16.0 / 9.0;
    for (n, to) in [(0, [100.0, 90.0]), (1, [700.0, 10.0]), (2, [5000.0, 5000.0]), (3, [-50.0, 400.0]), (2, [0.0, 0.0])] {
        let moved = view::drag_corner(&frame, n, to, camera, aspect, false);
        let [w, h] = moved.size();
        assert!(moved.is_valid() && (w / h - aspect).abs() < 1e-9, "{moved:?}");
        assert!(moved.corners.iter().all(|c| (-1e-9..=800.0 + 1e-9).contains(&c[0]) && (-1e-9..=600.0 + 1e-9).contains(&c[1])), "{moved:?}");
        let held = (n + 2) % 4;
        assert!((0..2).all(|k| (moved.corners[held][k] - frame.corners[held][k]).abs() < 1e-9));
    }
    let free = view::drag_corner(&frame, 1, [600.0, 150.0], camera, aspect, true);
    assert_eq!((free.corners[1], free.corners[0], free.corners[2]), ([600.0, 150.0], frame.corners[0], frame.corners[2]));
    // Never crossed.
    assert_eq!(view::drag_corner(&frame, 1, [100.0, 500.0], camera, aspect, true), frame);
    assert_eq!(view::drag_all(&frame, [-900.0, 900.0], camera).corners[3], [0.0, 600.0]);
}

/// The window and the assistant, without any window system.
struct Bench {
    ctx: egui::Context,
    calibration: Calibration,
    history: History,
    project: PathBuf,
    screens: Vec<Screen>,
    camera: String,
    time: Instant,
}

fn screen(n: usize) -> Screen {
    Screen { name: format!("HDMI-{n}"), width: 640, height: 400, x: 0, y: 0, main: false }
}

impl Bench {
    fn new(name: &str) -> Self {
        camera::set_hardware_enabled(false);
        let folder = temporary(name);
        let mut calibration = Calibration::new(&folder.join("config"));
        calibration.detect = || vec![screen(1), screen(2)];
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let (history, _) = checkerboard(&folder);
        let camera = format!("straighten {name}");
        Self { ctx, calibration, history, project: folder.join("show.projekt"), screens: vec![screen(1), screen(2)], camera, time: Instant::now() }
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> Option<Result<Command, String>> {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(640.0, 400.0))),
            time: Some(self.time.elapsed().as_secs_f64()),
            events,
            ..Default::default()
        };
        let mut result = None;
        let mut output = self.ctx.clone().run_ui(input, |ui| {
            self.calibration.escape(ui.ctx());
            self.calibration.frame(ui.ctx(), false, Some(&self.project), &self.screens);
            result = self.calibration.straighten_window(ui.ctx(), false, self.history.graph(), &|_| None, &self.screens);
        });
        output.textures_delta.clear();
        std::thread::sleep(Duration::from_millis(5));
        result
    }

    fn until(&mut self, what: &str, done: impl Fn(&Calibration) -> bool) {
        let start = Instant::now();
        while !done(&self.calibration) {
            assert!(start.elapsed() < Duration::from_secs(120), "{what}: {:?} {:?} {:?}", self.calibration.failure, self.calibration.stopped, self.calibration.straighten.message);
            self.frame(vec![]);
        }
    }

    /// Files the measurements of a wall, and opens the window on them.
    fn open(&mut self, wall: Wall) {
        self.frame(vec![]);
        let folder = self.calibration.folder.clone().unwrap();
        let paths: Vec<PathBuf> = (0..wall.len()).map(|n| measurement::save(&folder, &measured(wall, n, [320, 240], 0.0), false).unwrap()).collect();
        self.calibration.refresh_entries();
        self.calibration.open_straighten(&paths);
        self.until("computed", |c| c.straighten.plan.is_some());
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        camera::remove_virtual_device(&self.camera);
        let _ = std::fs::remove_dir_all(self.project.parent().unwrap());
    }
}

#[test]
fn the_window_goes_from_the_files_to_a_command_for_the_graph_as_it_is_now() {
    let mut bench = Bench::new("window");
    bench.open(TWO);
    let state = &bench.calibration.straighten;
    assert!(state.plan.as_ref().unwrap().is_ok() && state.photo.is_some() && !state.placed);
    let plan = state.plan.clone().unwrap().unwrap();
    let masks: Vec<_> = plan.parts.iter().map(|p| p.mask.clone()).collect();
    // The graph changes while the files are written: the command follows it.
    let ctx = bench.ctx.clone();
    let folder = bench.calibration.folder.clone().unwrap();
    bench.calibration.straighten.writing = super::Job::start(&ctx, move |_| files::write(&folder, &masks)).ok();
    let added = bench.history.apply(Command::AddNode { kind: "texture.noise".into(), position: [0.0, 300.0], name: None }).unwrap().created.unwrap();
    let before: Vec<_> = bench.history.graph().nodes().cloned().collect();
    let start = Instant::now();
    let command = loop {
        assert!(start.elapsed() < Duration::from_secs(30));
        if let Some(command) = bench.frame(vec![]) {
            break command.unwrap();
        }
    };
    let component = bench.history.apply(command).unwrap().created.unwrap();
    let g = bench.history.graph();
    assert!(g.is_component(component) && g.node(added).is_some());
    let screens: Vec<_> = g.nodes().filter(|n| n.kind == "output.screen").map(|n| n.params["screen"].clone()).collect();
    assert_eq!(screens, [ParamValue::Int(1), ParamValue::Int(2)]);
    bench.history.undo().unwrap();
    assert!(bench.history.graph().nodes().eq(before.iter()));
    // The source is gone: nothing is built.
    let source = bench.calibration.straighten.source.unwrap();
    bench.history.apply(Command::RemoveNode { node: source }).unwrap();
    assert!(bench.calibration.straighten.command(bench.history.graph(), &bench.screens, vec![None, None]).is_err());
    // Another project: the window closes.
    bench.project = bench.project.with_file_name("other").join("show.projekt");
    bench.frame(vec![]);
    assert!(!bench.calibration.straighten.open);
    bench.project = bench.project.parent().unwrap().with_file_name("show.projekt");
}

/// The assistant about to measure two projectors, with the simulated camera.
fn series_of_two(name: &str) -> Bench {
    let mut bench = Bench::new(name);
    bench.frame(vec![]);
    bench::install(&bench.camera, Scene { camera: [320, 240] }, 60.0, bench.calibration.stage.clone());
    bench.calibration.open = true;
    bench.calibration.source = Source::Camera;
    bench.calibration.watched = Some(Watched::open(bench.camera.clone(), None));
    bench.calibration.step = Step::Measure;
    bench.calibration.straighten.series = Some(series::Series::new(vec!["HDMI-1".into(), "HDMI-2".into()]));
    bench
}

fn assert_series_is_over(bench: &Bench) {
    let calibration = &bench.calibration;
    assert_eq!(calibration.failure, None);
    assert!(!calibration.projecting() && !calibration.open && calibration.straighten.series.is_none());
    let (paths, motion) = calibration.straighten.control.clone().unwrap();
    assert!(paths.len() == 2 && motion < 0.5, "{motion}");
    let outputs: Vec<String> = paths.iter().map(|p| measurement::load(p).unwrap().output).collect();
    assert_eq!(outputs, ["HDMI-1", "HDMI-2"]);
}

#[test]
fn a_series_projects_on_each_screen_with_the_others_black_then_checks_the_camera() {
    let mut bench = series_of_two("series");
    let (ctx, screens) = (bench.ctx.clone(), bench.screens.clone());
    // Nothing is projected before the other screen is black.
    bench.calibration.project(&ctx, Purpose::Measure, &screens);
    assert!(bench.calibration.projection.is_none() && bench.calibration.projecting());
    bench.until("measuring", |c| c.projection.is_some());
    assert!(bench.calibration.straighten.is_covering() && bench.calibration.screen == Some(0));
    // Escape gives everything back.
    let escape = egui::Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    bench.frame(vec![escape]);
    assert!(!bench.calibration.projecting() && !bench.calibration.straighten.is_covering());
    // Each result launches the next projection by itself: the other screen, then the first again.
    for (n, next) in [(0, 1), (1, 0)] {
        assert!(bench.calibration.series_result(&ctx, Review::new(measured(TWO, n, [320, 240], 0.0))).is_none());
        bench.until("next", |c| c.projection.is_some());
        assert_eq!(bench.calibration.screen, Some(next));
        (bench.calibration.projection, bench.calibration.job) = (None, None);
        bench.frame(vec![]);
        assert!(!bench.calibration.projecting());
    }
    assert!(bench.calibration.series_result(&ctx, Review::new(measured(TWO, 0, [320, 240], 0.0))).is_none());
    bench.until("saved", |c| c.straighten.open || c.failure.is_some());
    assert_series_is_over(&bench);
}

#[test]
#[ignore = "one minute: three whole measures, at the pace of the camera"]
fn a_whole_series_needs_no_hand() {
    let mut bench = series_of_two("whole series");
    let (ctx, screens) = (bench.ctx.clone(), bench.screens.clone());
    bench.calibration.project(&ctx, Purpose::Measure, &screens);
    bench.until("series", |c| c.straighten.open || c.failure.is_some());
    assert_series_is_over(&bench);
}

#[test]
fn a_camera_that_moved_or_a_missing_screen_stops_the_series() {
    let mut bench = Bench::new("moved");
    bench.frame(vec![]);
    let ctx = bench.ctx.clone();
    bench.calibration.source = Source::File;
    bench.calibration.step = Step::Measure;
    bench.calibration.straighten.series = Some(series::Series::new(vec!["HDMI-1".into(), "HDMI-2".into()]));
    let mut give = |n: usize, shift: f64| bench.calibration.series_result(&ctx, Review::new(measured(TWO, n, [320, 240], shift))).is_none();
    // The second look at the first projector is two pixels away.
    assert!(give(0, 0.0) && give(1, 0.0) && give(0, 2.0));
    assert!(bench.calibration.failure.is_some());
    assert!(measurement::list(bench.calibration.folder.as_ref().unwrap()).is_empty(), "nothing is kept");
    bench.calibration.project(&ctx, Purpose::Film, &[screen(2)]);
    assert!(!bench.calibration.projecting() && bench.calibration.stopped.is_some());
    // Without a series, a result is shown as usual.
    bench.calibration.straighten = Straighten::default();
    assert!(bench.calibration.series_result(&ctx, Review::new(measured(TWO, 0, [320, 240], 0.0))).is_some());
}

/// Makes the measurements of `scripts/gui-test/audit/windows/calibration-warp.scenario`:
/// `PROJEKT_CALIBRATION_FIXTURES=folder cargo test -p projekt-app makes_the_measurements -- --ignored`.
#[test]
#[ignore = "writes fixtures"]
fn makes_the_measurements_of_the_interface_test() {
    let folder = PathBuf::from(std::env::var_os("PROJEKT_CALIBRATION_FIXTURES").expect("PROJEKT_CALIBRATION_FIXTURES"));
    for n in 0..2 {
        measurement::save(&folder, &measured(TWO, n, [640, 480], 0.0), true).unwrap();
    }
}

#[test]
fn a_series_left_or_overtaken_by_another_project_keeps_what_it_measured() {
    let mut bench = series_of_two("series-unsaved");
    bench.frame(vec![]);
    let ctx = bench.ctx.clone();
    let review = Review::new(measured(TWO, 0, [320, 240], 0.0));
    assert!(bench.calibration.series_result(&ctx, review).is_none());
    assert!(bench.calibration.unsaved(), "told when Projekt closes");
    bench.calibration.project_replaced();
    assert!(bench.calibration.straighten.series.is_none() && bench.calibration.unsaved());
    assert!(measurement::list(bench.calibration.folder.as_ref().unwrap()).is_empty(), "not written on its own");
}
