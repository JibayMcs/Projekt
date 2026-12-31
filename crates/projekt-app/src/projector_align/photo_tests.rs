//! A simulated building lit by a projector of known pose and filmed by a camera of known pose:
//! the structured light is decoded for real, the measurement is saved and read back, the points are
//! clicked on its photo (and on the output), and the projector found is compared with the real one.

use std::rc::Rc;

use egui::{Event, vec2};
use projekt_engine::geometry::Geometry;
use projekt_graph::camera::CameraSettings;
use projekt_graph::projector_solve::project;
use projekt_graph::structured_light::{DecodeOptions, Decoder, GrayFrame, PatternSettings};
use projekt_graph::{Command, History};

use super::super::super::Framing;
use super::super::shared::Shared;
use super::*;
use crate::calibration::measurement::Photo;
use crate::framing::Env;
use crate::mapping::{Mapping, Surface};
use crate::preview_modes::Clock;
use crate::sync;

type Vec3 = [f64; 3];

const PROJECTOR: [u32; 2] = [1280, 720];
const CAMERA: [usize; 2] = [960, 540];
const ASPECT: f64 = 16.0 / 9.0;

/// A flat part of the building, facing the street: x and y ranges at a depth, and how much light
/// it sends back.
struct Wall {
    x: [f64; 2],
    y: [f64; 2],
    z: f64,
    albedo: f64,
}

/// The main wall with a dark window, a porch and a wing that stick out of it.
const BUILDING: [Wall; 4] = [
    Wall { x: [-2.0, 2.0], y: [0.0, 2.4], z: 0.0, albedo: 1.0 },
    Wall { x: [-0.7, 0.5], y: [0.0, 1.5], z: 0.6, albedo: 0.8 },
    Wall { x: [0.9, 1.6], y: [0.0, 2.0], z: 0.3, albedo: 0.9 },
    Wall { x: [-1.7, -1.1], y: [0.9, 1.7], z: 0.001, albedo: 0.0 },
];

/// The vertices the user takes: the outer corners of the main wall, then flush details (window
/// corners) on the parts that stick out.
const CORNERS: [Vec3; 8] = [
    [-2.0, 0.0, 0.0],
    [-2.0, 2.4, 0.0],
    [2.0, 2.4, 0.0],
    [2.0, 0.0, 0.0],
    [-0.5, 1.2, 0.6],
    [0.3, 0.5, 0.6],
    [1.1, 1.7, 0.3],
    [1.4, 0.6, 0.3],
];
/// The corner of the porch: a relief, where the camera sees two surfaces.
const EDGE: Vec3 = [-0.7, 1.5, 0.6];
/// A corner of the dark window.
const DARK: Vec3 = [-1.4, 1.3, 0.001];

fn projector() -> CameraSettings {
    CameraSettings { azimuth: 18.0, elevation: 4.0, distance: 7.0, fov: 38.0, target_y: 1.2, shift_y: 0.06, ..Default::default() }
}

fn camera() -> CameraSettings {
    CameraSettings { azimuth: -14.0, elevation: 2.0, distance: 6.0, fov: 46.0, target_y: 1.2, ..Default::default() }
}

/// The eye of `s` and the direction of the point `at` of its image (no roll).
fn ray(s: &CameraSettings, at: [f64; 2]) -> (Vec3, Vec3) {
    let [azimuth, elevation, distance, fov, tx, ty, tz, _, shift_x, shift_y] = s.values().map(f64::from);
    let ((sa, ca), (se, ce)) = (azimuth.to_radians().sin_cos(), elevation.to_radians().sin_cos());
    let back = [ce * sa, se, ce * ca];
    let (right, up) = ([ca, 0.0, -sa], [-se * sa, ce, -se * ca]);
    let f = 0.5 / (fov.to_radians() / 2.0).tan();
    let (x, y) = ((at[0] - 0.5 + shift_x) * ASPECT / f, (0.5 + shift_y - at[1]) / f);
    let eye = std::array::from_fn(|k| [tx, ty, tz][k] + distance * back[k]);
    (eye, std::array::from_fn(|k| x * right[k] + y * up[k] - back[k]))
}

/// The first wall met from `eye`: how far (in `direction`s), and where.
fn hit(eye: Vec3, direction: Vec3) -> Option<(f64, Vec3, &'static Wall)> {
    let crossed = BUILDING.iter().filter_map(|w| {
        let t = (w.z - eye[2]) / direction[2];
        let p: Vec3 = std::array::from_fn(|k| eye[k] + t * direction[k]);
        (t > 0.0 && (w.x[0]..=w.x[1]).contains(&p[0]) && (w.y[0]..=w.y[1]).contains(&p[1])).then_some((t, p, w))
    });
    crossed.min_by(|a, b| a.0.total_cmp(&b.0))
}

/// What a point of the camera image sees: the albedo there, and the projector pixel that lights it.
fn seen(at: [f64; 2]) -> (f64, Option<[u32; 2]>) {
    let (eye, direction) = ray(&camera(), at);
    let Some((_, p, wall)) = hit(eye, direction) else { return (0.0, None) };
    let lit = project(&projector(), ASPECT, p).filter(|q| q.iter().all(|v| (0.0..1.0).contains(v))).filter(|q| {
        // Not in the shadow of a part that sticks out.
        let (eye, direction) = ray(&projector(), *q);
        hit(eye, direction).is_some_and(|(_, first, _)| (0..3).all(|k| (first[k] - p[k]).abs() < 1e-6))
    });
    (wall.albedo, lit.map(|q| [(q[0] * f64::from(PROJECTOR[0])) as u32, (q[1] * f64::from(PROJECTOR[1])) as u32]))
}

/// The measurement of the building, through the patterns and their decoding.
fn measure() -> Measurement {
    let settings = PatternSettings { width: PROJECTOR[0], height: PROJECTOR[1], ..Default::default() };
    let [w, h] = CAMERA;
    let samples: Vec<[(f64, Option<[u32; 2]>); 4]> = (0..w * h)
        .map(|i| {
            [[0.25, 0.25], [0.75, 0.25], [0.25, 0.75], [0.75, 0.75]]
                .map(|[dx, dy]| seen([((i % w) as f64 + dx) / w as f64, ((i / w) as f64 + dy) / h as f64]))
        })
        .collect();
    let mut decoder = Decoder::new(&settings, &DecodeOptions::default(), CAMERA).unwrap();
    let mut white = Vec::new();
    for (step, pattern) in settings.sequence().into_iter().enumerate() {
        let level = |s: &[(f64, Option<[u32; 2]>); 4]| {
            let sum: f64 = s.iter().map(|(albedo, at)| albedo * (40.0 + at.map_or(0.0, |[x, y]| if pattern.is_lit(&settings, x, y) { 165.0 } else { 0.0 }))).sum();
            (6.0 + sum / 4.0) as u8
        };
        let pixels: Vec<u8> = samples.iter().map(level).collect();
        decoder.push(step, GrayFrame { width: w, height: h, pixels: &pixels }).unwrap();
        if step == settings.measured_steps().start {
            white = pixels;
        }
    }
    let photo = Photo { width: w, height: h, rgb: white.iter().flat_map(|v| [*v; 3]).collect() };
    Measurement { name: "Facade".into(), created: measurement::now(), output: "HDMI-1".into(), map: decoder.finish().unwrap(), photo }
}

fn screen() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 900.0))
}

struct Bench {
    ctx: Context,
    framing: Framing,
    mapping: Mapping,
    h: History,
    render: NodeId,
    output: NodeId,
    clock: Clock,
    time: f64,
    on_output: bool,
    folder: PathBuf,
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

impl Bench {
    /// A project with the measurement, its render and output, and the window open in photo mode.
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("projekt-align-photo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let project = folder.join("show.projekt");
        measurement::save(&measurement::folder(&project).unwrap(), &measure(), false).unwrap();
        let mut h = History::new(Graph::new());
        let mut add = |kind: &str| sync::apply(&mut h, Command::AddNode { kind: kind.into(), position: [0.0, 0.0], name: None }, None).unwrap().unwrap();
        let (cube, render, output) = (add("geometry.cube"), add(points::RENDER), add("output.screen"));
        for (from, to, port) in [(cube, render, "object1"), (render, output, "input")] {
            sync::apply(&mut h, Command::Connect { from: (from, "output".into()), to: (to, port.into()) }, None).unwrap();
        }
        let mut framing = Framing::default();
        framing.align.objects = vec![Rc::new(Geometry::from_mesh(projekt_engine::geometry::cube([1.0; 3], 1)))];
        framing.align.open(render);
        framing.set_calibration(Some(&project), &[]);
        let clock = Clock::new(Instant::now());
        let mut b = Self { ctx: Context::default(), framing, mapping: Mapping::default(), h, render, output, clock, time: 0.0, on_output: false, folder };
        b.frame(vec![]);
        let node = b.node();
        sync::apply(&mut b.h, points::size_command(node, (PROJECTOR[0], PROJECTOR[1])), None).unwrap();
        let state = b.framing.align.state.as_mut().unwrap();
        (state.photo.on, state.maximized) = (true, true);
        b.settle();
        b
    }

    fn node(&self) -> NodeId {
        points::aligned_of(self.h.graph(), self.render).unwrap()
    }

    fn list(&self) -> Vec<AlignPoint> {
        points::read(self.h.graph(), self.node()).unwrap()
    }

    fn mode(&self) -> &Mode {
        &self.framing.align.state.as_ref().unwrap().photo
    }

    fn take(&mut self, vertices: &[Vec3]) {
        let node = self.node();
        points::edit(&mut self.h, node, None, |list| list.extend(vertices.iter().map(|v| AlignPoint { model: *v, place: None, off: false }))).unwrap();
        self.settle();
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.05;
        let input = egui::RawInput { screen_rect: Some(screen()), time: Some(self.time), events, ..Default::default() };
        let Self { ctx, framing, mapping, h, clock, on_output, .. } = self;
        let mut out = ctx.run_ui(input, |ui| {
            if *on_output {
                let out = mapping.show(ui, screen(), screen(), (PROJECTOR[0], PROJECTOR[1]), h, true);
                assert!(out.errors.is_empty(), "{:?}", out.errors);
            } else {
                let env = Env { history: h, engine: None, texture: &|_| None, clock, time: 0.0 };
                let ctx = ui.ctx().clone();
                let errors = framing.show(&ctx, env);
                assert!(errors.is_empty(), "{errors:?}");
            }
        });
        out.textures_delta.clear();
    }

    /// Frames until the measurement is read and the projector found.
    fn settle(&mut self) {
        let start = Instant::now();
        while start.elapsed().as_secs() < 30 {
            self.frame(vec![]);
            let read = self.on_output || self.mode().shown.is_some();
            if read && !Shared::of(&self.ctx).lock().is_solving(self.node()) {
                return self.frame(vec![]);
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("still busy");
    }

    fn button(&mut self, pos: Pos2, pressed: bool) {
        self.frame(vec![Event::PointerMoved(pos), Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }]);
    }

    fn click(&mut self, at: Pos2) {
        self.time += 1.0;
        self.button(at, true);
        self.button(at, false);
        self.settle();
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.time += 1.0;
        self.button(from, true);
        self.frame(vec![Event::PointerMoved(from + (to - from) / 2.0)]);
        self.frame(vec![Event::PointerMoved(to)]);
        self.button(to, false);
        self.settle();
    }

    /// Where a vertex of the building is on the photo, to the nearest screen point as a mouse is.
    fn on_photo(&self, p: Vec3) -> Pos2 {
        let at = project(&camera(), ASPECT, p).unwrap();
        self.mode().shown.unwrap().screen([at[0] * CAMERA[0] as f64, at[1] * CAMERA[1] as f64]).round()
    }

    /// Puts crosses with the mouse on the real places of the facade, in the output window.
    fn place_on_output(&mut self, vertices: &[Vec3]) {
        self.mapping.start(self.h.graph(), self.output, &[self.render], Surface::Output);
        self.on_output = true;
        self.settle();
        for p in vertices {
            let q = project(&projector(), ASPECT, *p).unwrap();
            self.click(pos2((q[0] * 1600.0) as f32, (q[1] * 900.0) as f32));
        }
        self.mapping.stop();
        self.on_output = false;
        self.settle();
    }

    fn status(&self) -> Status {
        Shared::of(&self.ctx).lock().status(self.h.graph(), self.node(), &self.list())
    }
}

/// Distance in projector pixels between where the real projector and `found` light `p`.
fn apart(found: &CameraSettings, p: Vec3) -> f64 {
    let (a, b) = (project(found, ASPECT, p).unwrap(), project(&projector(), ASPECT, p).unwrap());
    ((a[0] - b[0]) * f64::from(PROJECTOR[0])).hypot((a[1] - b[1]) * f64::from(PROJECTOR[1]))
}

#[test]
fn the_projector_is_found_from_clicks_on_the_photo_mixed_with_the_mouse() {
    let mut b = Bench::new("pose");
    b.take(&CORNERS);
    // The first three with the mouse on the facade, the others on the photo.
    b.place_on_output(&CORNERS[..3]);
    assert_eq!(b.list().iter().filter(|p| p.place.is_some()).count(), 3);
    for p in &CORNERS[3..] {
        b.click(b.on_photo(*p));
    }
    let list = b.list();
    assert!(list.iter().all(|p| p.place.is_some()), "{list:?} {:?}", b.mode().refused);
    let mut worst = 0.0f64;
    for p in &list[3..] {
        let (got, real) = (p.place.unwrap(), project(&projector(), ASPECT, p.model).unwrap());
        worst = worst.max(((got[0] - real[0]) * 1280.0).hypot((got[1] - real[1]) * 720.0));
    }
    let s = b.status();
    let found = s.solution().expect("aligned");
    let gap = CORNERS.iter().chain([&DARK]).map(|p| apart(&found.settings, *p)).fold(0.0, f64::max);
    let distance: f64 = {
        let (a, b) = (ray(&found.settings, [0.5, 0.5]).0, ray(&projector(), [0.5, 0.5]).0);
        (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt()
    };
    println!("clicks off by {worst:.2} px at most, mean error {:.2} px, gap {gap:.2} px, position {distance:.3}, {:?}", found.mean_error, found.settings);
    assert!(found.valid && s.suspect().is_none(), "{found:?}");
    assert!(worst < 6.0 && gap < 6.0, "{worst} {gap}");
}

#[test]
fn a_place_not_measured_is_refused_and_a_marker_is_corrected_in_one_step() {
    let mut b = Bench::new("refused");
    b.take(&[DARK]);
    let revision = b.h.graph().revision();
    b.click(b.on_photo(DARK));
    assert_eq!(b.list()[0].place, None);
    assert_eq!(b.h.graph().revision(), revision);
    assert_eq!(b.mode().refused, Some(t!("projector_align.photo.refused_unlit")));
    // The exact corner of a relief: refused too.
    let node = b.node();
    points::edit(&mut b.h, node, None, |list| list[0].model = EDGE).unwrap();
    b.settle();
    let revision = b.h.graph().revision();
    b.click(b.on_photo(EDGE));
    assert_eq!((b.list()[0].place, b.h.graph().revision()), (None, revision));
    assert!(b.mode().refused.is_some());
    // Beside the building: nothing is lit there either.
    let corner = b.mode().shown.unwrap().screen([4.0, 4.0]);
    b.click(corner);
    assert_eq!((b.list()[0].place, b.h.graph().revision()), (None, revision));
    // A place put wrong with the mouse on the facade, then dragged to its place on the photo.
    let vertex = [-0.2, 0.7, 0.6];
    points::edit(&mut b.h, node, None, |list| list[0] = AlignPoint { model: vertex, place: None, off: false }).unwrap();
    let real = project(&projector(), ASPECT, vertex).unwrap();
    let wrong = [real[0] + 0.03, real[1]];
    points::edit(&mut b.h, node, None, |list| list[0].place = Some(wrong)).unwrap();
    b.settle();
    let shown = b.mode().shown.unwrap();
    let marker = {
        let Some((_, Ok(loaded))) = &b.framing.align.photos.read else { panic!("not read") };
        shown.screen(loaded.seen_at(wrong).expect("the camera sees the marker"))
    };
    // A click on the marker only takes it.
    let revision = b.h.graph().revision();
    b.click(marker);
    assert_eq!(b.h.graph().revision(), revision);
    b.drag(marker, b.on_photo(vertex));
    let place = b.list()[0].place.unwrap();
    assert!(((place[0] - real[0]) * 1280.0).hypot((place[1] - real[1]) * 720.0) < 4.0, "{place:?} {real:?}");
    b.h.undo().unwrap();
    let back = b.list()[0].place.unwrap();
    assert!((back[0] - wrong[0]).abs() < 1e-9 && (back[1] - wrong[1]).abs() < 1e-9, "one step for the whole drag: {back:?}");
}

#[test]
fn only_the_measurements_of_the_output_are_offered() {
    let mut h = History::new(Graph::new());
    let mut add = |kind: &str| sync::apply(&mut h, Command::AddNode { kind: kind.into(), position: [0.0, 0.0], name: None }, None).unwrap().unwrap();
    let (render, output) = (add(points::RENDER), add("output.screen"));
    let screens = ["eDP-1".to_string(), "HDMI-1".to_string()];
    assert_eq!(output_screens(h.graph(), render, &screens), None, "not linked");
    sync::apply(&mut h, Command::Connect { from: (render, "output".into()), to: (output, "input".into()) }, None).unwrap();
    assert_eq!(output_screens(h.graph(), render, &screens), None, "no screen chosen");
    let choose = |h: &mut History, i| sync::apply(h, Command::SetParam { node: output, param: "screen".into(), value: ParamValue::Int(i) }, None).unwrap();
    choose(&mut h, 2);
    assert_eq!(output_screens(h.graph(), render, &screens), Some(BTreeSet::from(["HDMI-1".to_string()])));
    choose(&mut h, 3);
    assert_eq!(output_screens(h.graph(), render, &screens), None, "the screen is unplugged");
}

#[test]
fn the_date_is_told_and_the_views_share_the_room() {
    assert_eq!(date(0), (1970, 1, 1, 0, 0));
    assert_eq!(date(951_782_400 + 3_661), (2000, 2, 29, 1, 1));
    assert_eq!(date(1_798_761_599), (2026, 12, 31, 23, 59));
    assert!(made(1_798_600_000, 1_798_600_000 + 3 * 86_400).contains('3'));
    let wide = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 400.0));
    let (model, photo) = split(wide, ASPECT as f32);
    assert!(model.right() < photo.left() && model.height() == 400.0);
    let tall = Rect::from_min_size(Pos2::ZERO, vec2(600.0, 700.0));
    let (model, photo) = split(tall, ASPECT as f32);
    assert!(model.bottom() < photo.top() && model.width() == 600.0);
}
