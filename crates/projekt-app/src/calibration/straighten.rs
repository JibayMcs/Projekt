//! "Straight image" window: from the measurements of the project to nodes that make the image
//! look straight from the place of the camera, with one projector or several (the calculation is
//! in `projekt_graph::camera_warp`, see `docs/dev/td/calibrage-camera.md`).
//!
//! - [`view`]: the photo, the frame drawn on it and what lights it;
//! - [`series`] and [`blackout`]: several projectors measured one after the other;
//! - [`files`]: the images of the fades.
//!
//! Reading, computing and writing are done by threads. The graph is only read here: the window
//! gives a command, built from the graph as it is when it is applied.

mod blackout;
mod files;
mod series;
mod view;

#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Arc;

use egui::ColorImage;
use projekt_graph::camera_warp::{self, DEFAULT_GAMMA, Frame, MAX_PROJECTORS, Output, Plan, Problem};
use projekt_graph::structured_light::CameraMap;
use projekt_graph::{Command, Graph, NodeId, PortType};
use projekt_i18n::t;

use super::measurement::{self, Entry, Measurement};
use super::unsaved::MAX_UNSAVED;
use super::{Calibration, Job};
use crate::screens::Screen;
use crate::theme;
use series::Series;

/// Longest side of the photo shown.
const PHOTO_SIDE: usize = 1280;

type Loaded = (PathBuf, Arc<Measurement>);
/// Size in pixels of the image of a node, when it is known.
type SizeOf<'a> = &'a dyn Fn(NodeId) -> Option<(u32, u32)>;

#[derive(Default)]
pub struct Straighten {
    open: bool,
    /// The page to choose the projectors to measure is shown, with those chosen.
    choosing: Option<Vec<bool>>,
    /// Folder of the measurements, and those that are used.
    folder: Option<PathBuf>,
    entries: Vec<(Entry, bool)>,
    loaded: Vec<Loaded>,
    /// The light of the chosen projectors together, and the size of the camera image.
    photo: Option<egui::TextureHandle>,
    camera: [usize; 2],

    frame: Option<Frame>,
    /// The user placed the frame: it is no longer proposed.
    placed: bool,
    /// The corners go where they are dragged, one by one.
    free: bool,
    gamma: Option<f32>,
    /// Node whose image is projected.
    source: Option<NodeId>,
    aspect: f64,

    work: Option<Job<Result<Answer, String>>>,
    plan: Option<Result<Plan, Problem>>,
    lights: Option<egui::TextureHandle>,
    writing: Option<Job<Result<Vec<Option<String>>, String>>>,
    /// Result of the last action: true if it went well.
    message: Option<(bool, String)>,

    pub(super) series: Option<Series>,
    /// Measurements made together, and how far the camera moved meanwhile.
    pub(super) control: Option<(Vec<PathBuf>, f64)>,
}

impl Straighten {
    pub fn is_covering(&self) -> bool {
        self.series.as_ref().is_some_and(Series::is_covering)
    }

    pub fn uncover(&mut self) {
        if let Some(series) = &mut self.series {
            series.uncover();
        }
    }

    /// Ends the series, and gives what it had collected without filing it, with the project it was
    /// measured for.
    pub fn end_series(&mut self) -> (Vec<Measurement>, (Option<PathBuf>, u32)) {
        self.series.take().map(Series::into_unsaved).unwrap_or_default()
    }

    /// Whether a series holds measurements that are in no file yet.
    pub fn series_unsaved(&self) -> bool {
        self.series.as_ref().is_some_and(Series::unsaved)
    }

    /// Measurements of a series going on, in no file yet.
    pub fn unsaved_count(&self) -> usize {
        self.series.as_ref().map_or(0, Series::count)
    }

    /// Whether a series is going on.
    pub fn is_series(&self) -> bool {
        self.series.is_some()
    }

    fn chosen(&self) -> Vec<PathBuf> {
        self.entries.iter().filter(|(_, chosen)| *chosen).map(|(e, _)| e.path.clone()).collect()
    }

    /// Computes again, from a thread. The previous calculation is dropped.
    fn compute(&mut self, ctx: &egui::Context) {
        (self.work, self.plan, self.message) = (None, None, None);
        let paths = self.chosen();
        if paths.is_empty() {
            (self.photo, self.frame, self.lights) = (None, None, None);
            self.loaded.clear();
            return;
        }
        let photo = self.photo.is_none() || !self.loaded.iter().map(|(p, _)| p).eq(&paths);
        let request = Request {
            paths,
            known: self.loaded.clone(),
            frame: self.frame.filter(|_| self.placed),
            camera: self.camera,
            aspect: self.aspect,
            gamma: self.gamma.unwrap_or(DEFAULT_GAMMA),
            photo,
        };
        match Job::start(ctx, move |_| request.answer()) {
            Ok(job) => self.work = Some(job),
            Err(e) => self.message = Some((false, e)),
        }
    }

    fn poll(&mut self, ctx: &egui::Context) {
        let Some(answer) = self.work.as_ref().and_then(Job::poll) else { return };
        self.work = None;
        let answer = match answer {
            Some(Ok(answer)) => answer,
            Some(Err(e)) => return self.message = Some((false, e)),
            None => return self.message = Some((false, t!("calibration.error.crashed"))),
        };
        self.loaded = answer.loaded;
        if let Some(photo) = answer.photo {
            self.photo = Some(ctx.load_texture("calibration-straighten", photo, egui::TextureOptions::LINEAR));
        }
        if answer.camera != self.camera {
            self.placed = false;
        }
        (self.camera, self.frame) = (answer.camera, answer.frame);
        self.lights = match &answer.plan {
            Some(Ok(plan)) => Some(ctx.load_texture("calibration-lights", view::lights(plan), egui::TextureOptions::LINEAR)),
            _ => None,
        };
        self.plan = answer.plan;
    }

    /// Command that adds the nodes, from the graph as it is now.
    fn command(&self, graph: &Graph, screens: &[Screen], masks: Vec<Option<String>>) -> Result<Command, String> {
        let (Some(Ok(plan)), Some(source)) = (&self.plan, self.source) else { return Err(t!("calibration_warp.error.changed")) };
        if graph.node(source).is_none() || masks.len() != plan.parts.len() {
            return Err(t!("calibration_warp.error.changed"));
        }
        let outputs = plan.parts.iter().zip(masks).zip(&self.loaded).map(|((part, mask), (_, measurement))| {
            let screen = screens.iter().position(|s| s.name == measurement.output).map_or(0, |i| i as i32 + 1);
            Output { part: part.clone(), mask, screen }
        });
        camera_warp::build(graph, source, &outputs.collect::<Vec<_>>())
    }
}

/// What a calculation starts from.
struct Request {
    paths: Vec<PathBuf>,
    known: Vec<Loaded>,
    /// Frame placed by the user, on a photo of this size.
    frame: Option<Frame>,
    camera: [usize; 2],
    aspect: f64,
    gamma: f32,
    photo: bool,
}

struct Answer {
    loaded: Vec<Loaded>,
    camera: [usize; 2],
    photo: Option<ColorImage>,
    frame: Option<Frame>,
    /// `None`: no frame fits in the light.
    plan: Option<Result<Plan, Problem>>,
}

impl Request {
    fn answer(self) -> Result<Answer, String> {
        let mut loaded = Vec::new();
        for path in self.paths {
            let known = self.known.iter().find(|(p, _)| *p == path).map(|(_, m)| m.clone());
            let measurement = match known {
                Some(measurement) => measurement,
                None => Arc::new(measurement::load(&path)?),
            };
            loaded.push((path, measurement));
        }
        let maps: Vec<&CameraMap> = loaded.iter().map(|(_, m)| &m.map).collect();
        let camera = maps.first().map_or([0; 2], |m| [m.width, m.height]);
        let same = maps.iter().all(|m| [m.width, m.height] == camera);
        let photo = (self.photo && same).then(|| together(&loaded));
        if !same {
            return Ok(Answer { camera, photo, frame: None, plan: Some(Err(Problem::OtherCamera)), loaded });
        }
        let placed = self.frame.filter(|_| camera == self.camera);
        let frame = placed.or_else(|| camera_warp::largest_frame(&maps, self.aspect));
        let plan = frame.map(|frame| camera_warp::plan(&maps, &frame, self.gamma));
        Ok(Answer { camera, photo, frame, plan, loaded })
    }
}

/// The scene lit by all the projectors: the brightest of the photos at each point.
fn together(loaded: &[Loaded]) -> ColorImage {
    let first = &loaded[0].1.photo;
    let step = first.width.max(first.height).div_ceil(PHOTO_SIDE).max(1);
    let size = [first.width / step, first.height / step];
    let pixels = (0..size[0] * size[1]).map(|i| {
        let at = ((i / size[0]) * step * first.width + (i % size[0]) * step) * 3;
        let [r, g, b] = [0, 1, 2].map(|k| loaded.iter().map(|(_, m)| m.photo.rgb[at + k]).max().unwrap_or(0));
        egui::Color32::from_rgb(r, g, b)
    });
    ColorImage::new(size, pixels.collect())
}

/// Nodes whose image can be projected, those that already are first.
fn sources(graph: &Graph) -> Vec<NodeId> {
    let has_image = |id: NodeId| graph.outputs_of(id).iter().any(|p| p.type_ == PortType::Texture);
    let shown = |id: NodeId| graph.links().any(|l| l.from.node == id && graph.node(l.to.node).is_some_and(|n| n.kind == "output.screen"));
    let mut list: Vec<NodeId> = graph.nodes().map(|n| n.id).filter(|id| has_image(*id) && (graph.parent_of(*id).is_none() || shown(*id))).collect();
    list.sort_by_key(|id| (!shown(*id), graph.parent_of(*id).is_some(), std::cmp::Reverse(*id)));
    list
}

impl Calibration {
    /// In the last step of the assistant.
    pub(super) fn straighten_button(&mut self, ui: &mut egui::Ui) {
        let Some(review) = &self.review else { return };
        let (name, created) = (&review.measurement.name, review.measurement.created);
        let file = self.entries.iter().find(|e| e.damaged.is_none() && e.name == *name && e.created == created).filter(|_| self.saved);
        let path = file.map(|e| e.path.clone());
        let button = ui.add_enabled(path.is_some(), egui::Button::new(t!("calibration_warp.open")));
        let button = button.on_hover_text(t!("calibration_warp.open_tooltip")).on_disabled_hover_text(t!("calibration_warp.open_unsaved"));
        if let (true, Some(path)) = (button.clicked(), path) {
            self.close();
            self.open_straighten(&[path]);
        }
    }

    /// Opens the window on these measurements.
    fn open_straighten(&mut self, chosen: &[PathBuf]) {
        let entries = self.entries.iter().map(|e| (e.clone(), chosen.contains(&e.path))).collect();
        let source = self.straighten.source;
        self.straighten = Straighten { open: true, folder: self.folder.clone(), entries, source, ..Default::default() };
    }

    /// The window, for this frame. Gives the command that adds the nodes, or why it cannot be
    /// built, when the user asked for them. `locked`: the performance view is on.
    pub fn straighten_window(
        &mut self,
        ctx: &egui::Context,
        locked: bool,
        graph: &Graph,
        size_of: SizeOf,
        screens: &[Screen],
    ) -> Option<Result<Command, String>> {
        if !self.straighten.open || locked {
            return None;
        }
        if self.straighten.folder != self.folder {
            // Another project: nothing of the previous one may reach its graph.
            self.straighten = Straighten::default();
            return None;
        }
        let state = &mut self.straighten;
        state.poll(ctx);
        let list = sources(graph);
        if state.source.is_none_or(|s| !list.contains(&s)) {
            state.source = list.first().copied();
        }
        let [w, h] = state.source.and_then(size_of).map_or(graph.resolution(), |(w, h)| [w, h]);
        let aspect = f64::from(w.max(1)) / f64::from(h.max(1));
        let aspect_changed = (aspect - state.aspect).abs() > 1e-6;
        if aspect_changed {
            state.aspect = aspect;
            // A frame placed by hand keeps its corners when they are free.
            state.placed &= state.free;
        }
        if (aspect_changed || (state.work.is_none() && state.loaded.is_empty() && state.message.is_none())) && !state.chosen().is_empty() {
            state.compute(ctx);
        }

        let mut result = None;
        if let Some(answer) = state.writing.as_ref().and_then(Job::poll) {
            state.writing = None;
            result = Some(match answer {
                Some(Ok(masks)) => state.command(graph, screens, masks),
                Some(Err(e)) => Err(e),
                None => Err(t!("calibration.error.crashed")),
            });
        }
        let mut act = view::Act::None;
        let shown = theme::Floating::new("calibration-straighten", t!("calibration_warp.title")).width(theme::WINDOW_WIDTH_WIDE).show(ctx, |ui| {
            act = if self.straighten.choosing.is_some() { self.choose_projectors(ui, screens) } else { self.straighten.ui(ui, graph, &list, screens) };
        });
        // Checked before the state is borrowed: a series may not start at the limit.
        let full = self.unsaved_full();
        let state = &mut self.straighten;
        match act {
            view::Act::None => {}
            view::Act::Compute => state.compute(ctx),
            view::Act::Create => {
                if let (Some(Ok(plan)), Some(folder)) = (&state.plan, state.folder.clone()) {
                    let masks: Vec<_> = plan.parts.iter().map(|p| p.mask.clone()).collect();
                    if masks.iter().all(Option::is_none) {
                        result = Some(state.command(graph, screens, vec![None; masks.len()]));
                    } else {
                        match Job::start(ctx, move |_| files::write(&folder, &masks)) {
                            Ok(job) => state.writing = Some(job),
                            Err(e) => state.message = Some((false, e)),
                        }
                    }
                }
            }
            view::Act::Choose => state.choosing = Some(series::usual_targets(screens)),
            view::Act::Measure(_) if full => state.message = Some((false, t!("calibration.unsaved.limit", count = MAX_UNSAVED))),
            view::Act::Measure(targets) => {
                *state = Straighten { series: Some(Series::new(targets)), source: state.source, ..Default::default() };
                (self.open, self.step) = (true, super::Step::Frame);
                (self.failure, self.stopped, self.filmed, self.message) = (None, None, false, None::<(bool, String)>);
                return None;
            }
        }
        match &result {
            Some(Ok(_)) => state.message = Some((true, t!("calibration_warp.created"))),
            Some(Err(e)) => state.message = Some((false, e.clone())),
            None => {}
        }
        if shown.closed {
            state.open = false;
        }
        result
    }
}

/// Why nothing can be shown, for the user.
fn problem_text(problem: Problem, loaded: &[Loaded]) -> String {
    let name = |n: usize| loaded.get(n).map(|(_, m)| m.name.clone()).unwrap_or_default();
    match problem {
        Problem::Count => t!("calibration_warp.problem.count", max = MAX_PROJECTORS),
        Problem::OtherCamera => t!("calibration_warp.problem.other_camera"),
        Problem::InvalidFrame => t!("calibration_warp.problem.frame"),
        Problem::NotInFrame(n) => t!("calibration_warp.problem.not_in_frame", name = name(n)),
        Problem::Folded(n) => t!("calibration_warp.problem.folded", name = name(n)),
    }
}

