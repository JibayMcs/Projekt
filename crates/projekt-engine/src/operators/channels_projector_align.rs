//! `channels.projector_align`: the projector found by [`projekt_graph::projector_solve`], as the
//! channels of a Camera 3D (`azimuth` ... `shift_y`) plus `exact_camera` (the 3D nodes then take the
//! pose as it is), `error` (mean error in pixels, -1 without a result) and `valid`.
//!
//! When the pairs are refused, the channels of the camera are absent: a linked 3D node goes back
//! to its own parameters instead of showing a wrong projector. A result above the tolerance is
//! published, so that it can be looked at, with `valid` at 0.
//!
//! The projector is computed again only when the pairs or the settings change.
//!
//! A computation takes milliseconds, and tens of milliseconds when a false pair has to be looked
//! for (see `docs/dev/td/calage-3d.md`). Offline, and for a snapshot ([`crate::Context::synchronous`]),
//! it runs when the node is evaluated, so that every frame is the same from one run to another. Live,
//! it runs on its own thread: the node keeps its last projector meanwhile and asks to be evaluated
//! again until the new one is there.

use std::sync::mpsc::{self, Receiver, TryRecvError};

use crate::{Context, OpResult, Operator, Params, operator};
use projekt_graph::camera::{CameraSettings, EXACT_CAMERA_CHANNEL};
use projekt_graph::projector_solve::{Solution, SolveOptions, active_pairs, parse_points, solve};

/// Pairs (the text, as written) and settings: what a projector is computed from.
type Key = (String, SolveOptions);

/// What a computation gives: the channels, and the info and warning shown.
#[derive(Default)]
struct Found {
    channels: Vec<(String, f32)>,
    info: Option<String>,
    warning: Option<String>,
}

/// A computation running on its own thread, for the pairs and settings of `key`.
struct Job {
    key: Key,
    answer: Receiver<Found>,
}

#[derive(Default)]
struct ProjectorAlign {
    /// Pairs and settings of the projector below.
    solved: Option<Key>,
    found: Found,
    /// Live only: the computation in progress.
    job: Option<Job>,
}

fn options(p: &Params<'_>) -> SolveOptions {
    SolveOptions {
        width: f64::from(p.int("width").max(1)),
        height: f64::from(p.int("height").max(1)),
        fov: p.bool("lock_fov").then(|| f64::from(p.float("fov"))),
        shift: p.bool("lock_shift").then(|| [f64::from(p.float("shift_x")), f64::from(p.float("shift_y"))]),
        tolerance: f64::from(p.float("tolerance").max(0.0)),
    }
}

/// Computes the projector of the pairs and settings of `key`.
fn compute(key: &Key) -> Found {
    let (text, options) = key;
    let needed = options.min_pairs();
    // Unreadable pairs are refused like the unusable ones.
    let points = parse_points(text);
    // The points not placed yet or set aside do not count, but the others keep their number.
    let (pairs, numbers) = points.as_deref().map(active_pairs).unwrap_or_default();
    let result = match points {
        Ok(_) if pairs.is_empty() => None,
        Ok(_) => Some(solve(&pairs, &options).map_err(|e| e.renumbered(&numbers).to_string())),
        Err(e) => Some(Err(e)),
    };
    let found = result.as_ref().and_then(|r| r.as_ref().ok());
    let camera = found.map(|s| CameraSettings::NAMES.into_iter().zip(s.settings.values()).chain([(EXACT_CAMERA_CHANNEL, 1.0)]));
    let error = found.map_or(-1.0, |s| s.mean_error as f32);
    let valid = found.is_some_and(|s| s.valid);
    let channels = camera
        .into_iter()
        .flatten()
        .chain([("error", error), ("valid", f32::from(u8::from(valid)))])
        .map(|(name, value)| (name.to_string(), value))
        .collect();
    let (info, warning) = match &result {
        None => (Some(projekt_i18n::t!("engine.projector_align.no_pairs", needed = needed)), None),
        Some(Err(e)) => (None, Some(projekt_i18n::t!("engine.projector_align.refused", reason = e))),
        Some(Ok(s)) => (Some(info_text(s, &numbers)), warning_text(s, &numbers, options.tolerance)),
    };
    Found { channels, info, warning }
}

/// Starts the computation of `key` on its own thread.
fn start(key: Key) -> Job {
    let (sender, answer) = mpsc::channel();
    let job_key = key.clone();
    std::thread::spawn(move || {
        // Nobody waits for the answer once the node is gone: nothing to report then.
        let _ = sender.send(compute(&key));
    });
    Job { key: job_key, answer }
}

impl ProjectorAlign {
    /// Offline: computes the projector now if the pairs or the settings changed; true if it was computed.
    fn refresh(&mut self, key: Key) -> bool {
        if self.solved.as_ref() == Some(&key) {
            return false;
        }
        self.found = compute(&key);
        self.solved = Some(key);
        true
    }

    /// Live: the projector found last stays until the new one comes from its thread, which is
    /// started when the settings changed and none is running.
    fn refresh_live(&mut self, key: Key) {
        if let Some(job) = self.job.take() {
            match job.answer.try_recv() {
                Ok(found) => {
                    self.found = found;
                    self.solved = Some(job.key);
                }
                Err(TryRecvError::Empty) => {
                    self.job = Some(job);
                    return;
                }
                // The thread ended without an answer (a panic): the last projector stays until the
                // settings change, instead of starting the same computation again at each frame.
                Err(TryRecvError::Disconnected) => self.solved = Some(job.key),
            }
        }
        if self.solved.as_ref() != Some(&key) {
            self.job = Some(start(key));
        }
    }
}

/// `numbers`: index in the list of each pair solved.
fn info_text(s: &Solution, numbers: &[usize]) -> String {
    let [x, y, z] = s.position.map(|v| format!("{v:.2}"));
    let summary = projekt_i18n::t!(
        "engine.projector_align.info",
        error = format!("{:.2}", s.mean_error),
        count = s.errors.len(),
        x = x,
        y = y,
        z = z,
        fov = format!("{:.2}", s.settings.fov),
        shift_x = format!("{:.3}", s.settings.shift_x),
        shift_y = format!("{:.3}", s.settings.shift_y)
    );
    let errors: Vec<String> = s.errors.iter().zip(numbers).map(|(e, i)| format!("{}: {e:.1}", i + 1)).collect();
    format!("{summary}\n{}", projekt_i18n::t!("engine.projector_align.point_errors", errors = errors.join(" | ")))
}

fn warning_text(s: &Solution, numbers: &[usize], tolerance: f64) -> Option<String> {
    let mut lines = Vec::new();
    if !s.valid {
        let (error, tolerance) = (format!("{:.1}", s.mean_error), format!("{tolerance:.1}"));
        lines.push(projekt_i18n::t!("engine.projector_align.above_tolerance", error = error, tolerance = tolerance));
    }
    if let Some(i) = s.suspect {
        lines.push(projekt_i18n::t!("engine.projector_align.suspect", pair = numbers[i] + 1, error = format!("{:.1}", s.errors[i])));
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}

impl Operator for ProjectorAlign {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let key = (ctx.params.text("pairs"), options(&ctx.params));
        if ctx.synchronous() {
            self.refresh(key);
        } else {
            self.refresh_live(key);
        }
        Ok(OpResult::Channels(self.found.channels.clone()))
    }

    /// While a computation runs on its thread, the node is evaluated again as time moves, to pick
    /// its answer up.
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        self.job.is_some()
    }

    fn info(&self) -> Option<String> {
        self.found.info.clone()
    }

    fn warning(&self) -> Option<String> {
        self.found.warning.clone()
    }
}

operator!("channels.projector_align", ProjectorAlign);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render3d::Camera;
    use crate::tests::*;
    use projekt_graph::projector_solve::{AlignPair, project, write_pairs, write_points};
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    const POINTS: [[f64; 3]; 8] = [
        [-3.0, -2.0, 0.0],
        [3.0, -2.0, 0.0],
        [3.0, 2.0, 0.0],
        [-3.0, 2.0, 0.0],
        [-1.0, 0.5, 1.5],
        [1.5, 1.0, 1.0],
        [0.0, -1.0, 2.0],
        [2.0, 0.0, -1.5],
    ];

    fn truth() -> CameraSettings {
        CameraSettings { azimuth: 20.0, elevation: -5.0, distance: 9.0, fov: 40.0, roll: 3.0, shift_x: 0.05, shift_y: 0.4, ..Default::default() }
    }

    fn pairs(s: &CameraSettings) -> Vec<AlignPair> {
        let at = |p: [f64; 3]| project(s, 16.0 / 9.0, p).expect("in front");
        POINTS.iter().map(|p| AlignPair { x: p[0], y: p[1], z: p[2], u: at(*p)[0], v: at(*p)[1] }).collect()
    }

    fn channel(e: &crate::Engine, n: NodeId, name: &str) -> Option<f32> {
        e.channels(n).iter().find(|(c, _)| c == name).map(|(_, v)| *v)
    }

    /// The camera of the 3D nodes, in single precision, puts the points where they were pointed:
    /// ordinary projectors, one straight above, and one with a very long lens.
    #[test]
    fn the_camera_of_the_3d_nodes_expresses_the_projector_exactly() {
        let long = CameraSettings { fov: 2.5, distance: 150.0, shift_y: 0.0, ..truth() };
        for wanted in [truth(), CameraSettings { elevation: 90.0, ..truth() }, CameraSettings { elevation: -89.7, ..truth() }, long] {
            let known = SolveOptions { fov: (wanted.fov < 5.0).then_some(f64::from(wanted.fov)), ..Default::default() };
            let pairs = pairs(&wanted);
            let s = solve(&pairs, &known).unwrap_or_else(|e| panic!("{wanted:?}: {e}")).settings;
            let c = Camera::orbit_exact([s.target_x, s.target_y, s.target_z], s.distance, s.azimuth, s.elevation, s.fov, 16.0 / 9.0)
                .rolled(s.roll)
                .shifted(s.shift_x, s.shift_y);
            let m = c.view_projection();
            for p in &pairs {
                let q = [p.x as f32, p.y as f32, p.z as f32, 1.0];
                let v: [f32; 4] = std::array::from_fn(|r| (0..4).map(|k| m[k][r] * q[k]).sum());
                let (u, w) = (0.5 + 0.5 * v[0] / v[3], 0.5 - 0.5 * v[1] / v[3]);
                let error = ((f64::from(u) - p.u) * 1920.0).hypot((f64::from(w) - p.v) * 1080.0);
                assert!(error < 0.5, "{wanted:?}: {error} px");
            }
        }
    }

    #[test]
    fn a_linked_render_shows_the_points_where_they_were_pointed() {
        let Some(mut e) = engine() else { return };
        e.set_resolution(320, 180);
        // The results are read at once here: the live computation has its own test below.
        e.set_synchronous(true);
        // The second one looks straight down: outside the limits of the camera parameters.
        for wanted in [truth(), CameraSettings { elevation: 90.0, ..truth() }] {
            let mut g = History::new(Graph::new());
            let n = add_node(&mut g, "channels.projector_align");
            let pairs = pairs(&wanted);
            param(&mut g, n, "pairs", ParamValue::Text(write_pairs(&pairs)));
            let r = add_node(&mut g, "texture.render3d");
            param(&mut g, r, "halo", ParamValue::Float(0.0));
            param(&mut g, r, "background", ParamValue::Color([0.0, 0.0, 1.0, 1.0]));
            link(&mut g, n, r, "camera");
            // A small red ball on a point of the model.
            let ball = add_node(&mut g, "geometry.sphere");
            let place = add_node(&mut g, "geometry.transform");
            let red = add_node(&mut g, "geometry.material");
            link(&mut g, ball, place, "input");
            link(&mut g, place, red, "geometry");
            link(&mut g, red, r, "object1");
            param(&mut g, place, "scale", ParamValue::Float(0.12));
            param(&mut g, red, "color", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
            param(&mut g, red, "emission_color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
            param(&mut g, red, "emission_intensity", ParamValue::Float(1.0));
            for (i, p) in pairs.iter().enumerate() {
                for (name, v) in [("position_x", p.x), ("position_y", p.y), ("position_z", p.z)] {
                    param(&mut g, place, name, ParamValue::Float(v as f32));
                }
                e.evaluate(g.graph(), i as f32, &[r]).unwrap();
                assert_eq!((e.error(n), e.warning(n), e.error(r)), (None, None, None));
                assert_eq!(channel(&e, n, "valid"), Some(1.0));
                let image = e.read_rgba8(r).unwrap();
                let red: Vec<(f64, f64)> =
                    image.enumerate_pixels().filter(|(_, _, c)| c.0[0] > 128 && c.0[2] < 128).map(|(x, y, _)| (f64::from(x) + 0.5, f64::from(y) + 0.5)).collect();
                let (px, py) = (p.u * 320.0, p.v * 180.0);
                if !(8.0..312.0).contains(&px) || !(8.0..172.0).contains(&py) {
                    continue;
                }
                assert!(red.len() > 6, "point {i} is drawn");
                let count = red.len() as f64;
                let (x, y) = (red.iter().map(|q| q.0).sum::<f64>() / count, red.iter().map(|q| q.1).sum::<f64>() / count);
                assert!((x - px).hypot(y - py) < 1.0, "point {i}: ({x}, {y}) instead of ({px}, {py})");
            }
        }
    }

    #[test]
    fn a_refused_alignment_leaves_the_render_on_its_own_camera() {
        let Some(mut e) = engine() else { return };
        e.set_synchronous(true);
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "channels.projector_align");
        let pairs = pairs(&truth());
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.info(n).is_some() && e.warning(n).is_none(), "no pair yet: not a mistake");
        for text in [write_pairs(&pairs[..3]), "[{".to_string()] {
            param(&mut g, n, "pairs", ParamValue::Text(text));
            e.evaluate(g.graph(), 0.1, &[n]).unwrap();
            assert!(e.warning(n).is_some());
            assert_eq!((channel(&e, n, "valid"), channel(&e, n, "error"), channel(&e, n, "azimuth")), (Some(0.0), Some(-1.0), None));
        }
        // One pair far off: a result, not valid, and the pair is named.
        let mut wrong = pairs.clone();
        wrong[5].v += 0.05;
        param(&mut g, n, "pairs", ParamValue::Text(write_pairs(&wrong)));
        e.evaluate(g.graph(), 0.2, &[n]).unwrap();
        assert_eq!(channel(&e, n, "valid"), Some(0.0));
        assert!(channel(&e, n, "error").unwrap() > 5.0 && channel(&e, n, "azimuth").is_some());
        assert!(e.warning(n).unwrap().contains('6'), "{:?}", e.warning(n));
        // The first point set aside: the others keep their number.
        let mut points = parse_points(&write_pairs(&wrong)).unwrap();
        points[0].off = true;
        param(&mut g, n, "pairs", ParamValue::Text(write_points(&points)));
        e.evaluate(g.graph(), 0.3, &[n]).unwrap();
        assert!(e.warning(n).unwrap().contains('6'), "{:?}", e.warning(n));
        // The wrong one set aside: valid again.
        points[0].off = false;
        points[5].off = true;
        param(&mut g, n, "pairs", ParamValue::Text(write_points(&points)));
        e.evaluate(g.graph(), 0.4, &[n]).unwrap();
        assert_eq!((channel(&e, n, "valid"), e.warning(n)), (Some(1.0), None));
    }

    #[test]
    fn the_projector_is_computed_only_when_something_changes() {
        let (text, options) = (write_pairs(&pairs(&truth())), SolveOptions::default());
        let mut n = ProjectorAlign::default();
        assert!(n.refresh((text.clone(), options)));
        assert!(!n.refresh((text.clone(), options)));
        assert!(n.refresh((text.clone(), SolveOptions { height: 1200.0, ..options })));
        assert!(n.refresh((String::new(), options)));
        assert!(!n.refresh((String::new(), options)));
        assert!(!n.time_dependent(&Params::new(&dummy(), None)));
    }

    /// Live, the projector comes from its own thread: the node answers at once with what it had,
    /// and the answer is there a little later. The wait is bounded, the computation takes
    /// milliseconds; nothing here measures speed.
    #[test]
    fn live_the_projector_is_computed_on_its_own_thread() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "channels.projector_align");
        param(&mut g, n, "pairs", ParamValue::Text(write_pairs(&pairs(&truth()))));
        let started = std::time::Instant::now();
        let mut time = 0.0;
        e.evaluate(g.graph(), time, &[n]).unwrap();
        assert_eq!(channel(&e, n, "valid"), None, "the first answer is not waited for");
        while channel(&e, n, "valid").is_none() {
            assert!(started.elapsed() < std::time::Duration::from_secs(30), "the projector never came");
            std::thread::sleep(std::time::Duration::from_millis(5));
            time += 0.1;
            e.evaluate(g.graph(), time, &[n]).unwrap();
        }
        assert_eq!((channel(&e, n, "valid"), channel(&e, n, "error").is_some()), (Some(1.0), true));
    }

    fn dummy() -> projekt_graph::Node {
        let mut g = History::new(Graph::new());
        let n = add_node(&mut g, "channels.projector_align");
        g.graph().node(n).unwrap().clone()
    }
}
