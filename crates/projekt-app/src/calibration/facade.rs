//! "Surfaces on the photo" window: from a measurement of the assistant, the surfaces of
//! `texture.surfaces` are drawn on the photo of the facade, and land at the right place in the
//! projected image.
//!
//! - [`drafts`]: the shapes drawn, or proposed by [`projekt_graph::quad_detect`];
//! - [`convert`]: from the photo to the projector, quad or grid;
//! - [`realign`]: finding the surfaces again after the projector moved;
//! - [`place`]: the only writing in the graph, in one undo step;
//! - [`canvas`]: the photo, its zoom and its handles; [`panel`]: the settings beside it.
//!
//! Reading, searching, converting and realigning are done by threads: the window only reads their
//! news. The shapes of each measurement are kept while Projekt runs.

#[cfg(test)]
mod bench;
mod canvas;
mod convert;
mod drafts;
mod panel;
mod place;
mod realign;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use egui::{Color32, ColorImage, Context, TextureHandle, TextureOptions, Ui, vec2};
use projekt_graph::quad_detect::{FoundQuad, detect_quads};
use projekt_graph::structured_light::{GrayFrame, PixelState};
use projekt_graph::surfaces::Surface;
use projekt_graph::{History, NodeId};
use projekt_i18n::t;

use super::Job;
use super::measurement::{self, Entry, Measurement, Photo};
use crate::mapping::surfaces;
use crate::theme;
use canvas::{Canvas, Destination, Picker, Tool};
use convert::{Converted, Frame, convert, stands_on_wall};
use drafts::{Drafts, Linked, Status};
use place::Item;
use realign::Realigned;

const WIDTH: f32 = theme::SPACE_2XL * 52.0;
const HEIGHT: f32 = theme::SPACE_2XL * 32.0;
const SIDE_WIDTH: f32 = theme::SPACE_2XL * 14.0;
/// Longest side of the photo shown: enough to place a corner with the zoom.
const PHOTO_SIDE: usize = 2560;
const AREA_SIDE: usize = 1280;
const DEFAULT_SENSITIVITY: f32 = 0.5;

/// A measurement on screen.
struct Sheet {
    measurement: Arc<Measurement>,
    photo: TextureHandle,
    /// Tint over the measured places.
    area: TextureHandle,
}

impl Sheet {
    /// Not immediate for a large photo: to be called from a thread.
    fn new(ctx: &Context, measurement: Arc<Measurement>) -> Self {
        let photo = ctx.load_texture("facade-photo", photo_image(&measurement.photo), TextureOptions::LINEAR);
        let map = &measurement.map;
        let step = map.width.max(map.height).div_ceil(AREA_SIDE).max(1);
        let size = [map.width.div_ceil(step), map.height.div_ceil(step)];
        let pixels = (0..size[0] * size[1]).map(|i| match map.state(i % size[0] * step, i / size[0] * step) {
            PixelState::Unlit => Color32::TRANSPARENT,
            PixelState::Saturated | PixelState::Incoherent => theme::WARNING.gamma_multiply(0.5),
            PixelState::Raw | PixelState::Interpolated => theme::OK.gamma_multiply(0.3),
        });
        let area = ctx.load_texture("facade-area", ColorImage::new(size, pixels.collect()), TextureOptions::LINEAR);
        Self { measurement, photo, area }
    }
}

/// The photo, reduced by a whole number.
fn photo_image(photo: &Photo) -> ColorImage {
    let step = photo.width.max(photo.height).div_ceil(PHOTO_SIDE).max(1);
    let size = [photo.width / step, photo.height / step];
    let area = (step * step) as u32;
    let mut pixels = Vec::with_capacity(size[0] * size[1]);
    for y in 0..size[1] {
        for x in 0..size[0] {
            let mut sum = [0u32; 3];
            for (dy, dx) in (0..step).flat_map(|dy| (0..step).map(move |dx| (dy, dx))) {
                let i = ((y * step + dy) * photo.width + x * step + dx) * 3;
                (0..3).for_each(|k| sum[k] += u32::from(photo.rgb[i + k]));
            }
            let [r, g, b] = sum.map(|s| (s / area) as u8);
            pixels.push(Color32::from_rgb(r, g, b));
        }
    }
    ColorImage::new(size, pixels)
}

/// Shapes of the photo that stand on the measured wall.
fn search(measurement: &Measurement, sensitivity: f32, cancelled: &dyn Fn() -> bool) -> Vec<FoundQuad> {
    let photo = &measurement.photo;
    let gray: Vec<u8> = photo.rgb.chunks_exact(3).map(|c| ((u32::from(c[0]) * 54 + u32::from(c[1]) * 183 + u32::from(c[2]) * 19) >> 8) as u8).collect();
    let mut found = detect_quads(GrayFrame { width: photo.width, height: photo.height, pixels: &gray }, f64::from(sensitivity), cancelled);
    found.retain(|f| stands_on_wall(&measurement.map, &f.corners));
    found
}

/// The projector moved: what the user says about it.
#[derive(Default)]
struct Realignment {
    old: Option<Arc<Sheet>>,
    reading: Option<Job<Result<Arc<Sheet>, String>>>,
    phone_moved: bool,
    /// On the old photo, then on the new one.
    pickers: [Picker; 2],
    /// The surfaces asked, and their node.
    job: Option<(Job<Realigned>, NodeId)>,
    message: Option<String>,
}

/// Where the surfaces go.
#[derive(Default)]
struct Goal {
    output: Option<NodeId>,
    /// A node of the output; the nearest by default.
    node: Option<NodeId>,
    /// The user wants another node.
    fresh: bool,
}

pub struct Facade {
    open: bool,
    project: Option<PathBuf>,
    entries: Vec<Entry>,
    sheet: Option<Arc<Sheet>>,
    reading: Option<Job<Result<Arc<Sheet>, String>>>,
    drafts: Drafts,
    /// Shapes of the other measurements, by date.
    shelf: BTreeMap<u64, Drafts>,
    sensitivity: f32,
    searching: Option<Job<Vec<FoundQuad>>>,
    converting: Option<Job<Vec<(u64, u64, Converted)>>>,
    canvas: Canvas,
    covered: bool,
    goal: Goal,
    realignment: Option<Realignment>,
    message: Option<(bool, String)>,
    /// Revision of the graph after the last writing: its message goes with it.
    written: Option<u64>,
    /// Revision of the graph the links were last checked against.
    checked: u64,
}

impl Default for Facade {
    fn default() -> Self {
        Self {
            open: false,
            project: None,
            entries: Vec::new(),
            sheet: None,
            reading: None,
            drafts: Drafts::default(),
            shelf: BTreeMap::new(),
            sensitivity: DEFAULT_SENSITIVITY,
            searching: None,
            converting: None,
            canvas: Canvas::default(),
            covered: false,
            goal: Goal::default(),
            realignment: None,
            message: None,
            written: None,
            checked: u64::MAX,
        }
    }
}

/// What the window needs to know of the graph, for this frame.
struct Target {
    output: Option<NodeId>,
    node: Option<NodeId>,
    /// Surfaces of the node, or why they cannot be read.
    surfaces: Result<Vec<Surface>, String>,
    /// Size of the image of the output, and its place on the projector of the measurement shown.
    image: [u32; 2],
    frame: Frame,
}

/// What the "place" button would do.
#[derive(Debug, Default, PartialEq, Eq)]
struct Plan {
    new: Vec<u64>,
    corrected: Vec<u64>,
    /// Kept shapes with a corner nobody measured.
    blocked: Vec<String>,
    /// Conversions still awaited.
    waiting: bool,
}

impl Facade {
    /// Button of the assistant. Returns true when the window opens.
    pub fn open_button(&mut self, ui: &mut Ui, measurement: Option<&Arc<Measurement>>) -> bool {
        let clicked = ui.add_enabled(measurement.is_some(), egui::Button::new(t!("facade.open"))).on_hover_text(t!("facade.open_tooltip")).clicked();
        if let Some(measurement) = measurement.filter(|_| clicked) {
            self.open = true;
            self.message = None;
            let (measurement, ctx) = (measurement.clone(), ui.ctx().clone());
            self.read(ui.ctx(), move || Ok(Arc::new(Sheet::new(&ctx, measurement))));
        }
        clicked
    }

    /// The window. Returns a node to show in the editor, on request. `size`: size of the texture
    /// of a node. `locked`: the performance view is on.
    pub fn show(&mut self, ctx: &Context, h: &mut History, locked: bool, project: Option<&Path>, size: &dyn Fn(NodeId) -> Option<(u32, u32)>) -> Option<NodeId> {
        if self.project.as_deref() != project {
            self.change_project(project);
        }
        self.check_links(h);
        if !self.open || locked {
            return None;
        }
        self.poll(ctx);
        if self.written.is_some_and(|r| r != h.graph().revision()) {
            (self.written, self.message) = (None, None);
        }
        let target = self.target(h, size);
        let mut asked = Asked::default();
        let shown = theme::Floating::new("calibration-facade", t!("facade.title")).width(WIDTH).show(ctx, |ui| self.contents(ui, h, &target, &mut asked));
        if shown.closed {
            self.close();
        }
        if asked.place {
            self.place(h, &target);
        }
        if let Some(sheet) = &self.sheet {
            self.start_conversions(ctx, sheet.clone());
        }
        asked.select
    }

    fn close(&mut self) {
        self.open = false;
        (self.reading, self.searching, self.converting, self.realignment) = (None, None, None, None);
        self.canvas.clicks.clear();
    }

    /// First save, or "Save as": the same document under another name, only its measurements are
    /// elsewhere. A replaced document is told by [`Self::document_replaced`].
    fn change_project(&mut self, project: Option<&Path>) {
        self.project = project.map(Path::to_path_buf);
        self.list_entries();
    }

    /// Another document (new, opened, recovered, scene): its nodes are not those the shapes were
    /// written in, even with the same ids. The shapes that are not in a graph yet are not lost.
    pub fn document_replaced(&mut self) {
        for drafts in self.shelf.values_mut().chain([&mut self.drafts]) {
            for list in [&mut drafts.list, &mut drafts.refused] {
                list.retain(|d| d.linked.is_none() || d.changed || d.missing);
                list.iter_mut().for_each(|d| (d.linked, d.missing) = (None, false));
            }
            drafts.selected.clear();
        }
        (self.goal, self.realignment, self.message, self.written) = (Goal::default(), None, None, None);
        if self.drafts.list.is_empty() {
            self.close();
        }
    }

    /// A shape whose surface left the graph (undo, removal) is flagged as missing, not changed: the
    /// flag clears as soon as the surface is back, as undo and redo do.
    fn check_links(&mut self, h: &History) {
        let g = h.graph();
        if self.checked == g.revision() {
            return;
        }
        self.checked = g.revision();
        for drafts in self.shelf.values_mut().chain([&mut self.drafts]) {
            for d in drafts.list.iter_mut().chain(&mut drafts.refused) {
                let present = d.linked.as_ref().is_some_and(|l| surfaces::read(g, l.node).is_ok_and(|list| list.iter().any(|s| s.id == l.id)));
                d.missing = d.linked.is_some() && !present;
            }
        }
    }

    fn list_entries(&mut self) {
        self.entries = self.project.as_deref().and_then(measurement::folder).map(|f| measurement::list(&f)).unwrap_or_default();
    }

    fn target(&mut self, h: &History, size: &dyn Fn(NodeId) -> Option<(u32, u32)>) -> Target {
        let g = h.graph();
        let outputs = place::outputs(g);
        let output = self.goal.output.filter(|o| outputs.contains(o)).or(outputs.first().copied());
        let nodes = output.map(|o| place::surface_nodes(g, o)).unwrap_or_default();
        let node = if self.goal.fresh { None } else { self.goal.node.filter(|n| nodes.contains(n)).or(nodes.first().copied()) };
        let image = output.and_then(size).map_or(g.resolution(), |(w, h)| [w, h]);
        let projector = self.sheet.as_ref().map_or(image, |s| s.measurement.map.projector);
        Target { output, node, surfaces: node.map_or(Ok(Vec::new()), |n| surfaces::read(g, n)), image, frame: Frame::new(projector, image) }
    }

    // ---- threads -----------------------------------------------------------------------------

    fn read(&mut self, ctx: &Context, work: impl FnOnce() -> Result<Arc<Sheet>, String> + Send + 'static) {
        self.list_entries();
        match Job::start(ctx, move |_| work()) {
            Ok(job) => self.reading = Some(job),
            Err(e) => self.message = Some((false, e)),
        }
    }

    fn read_entry(&mut self, ctx: &Context, path: PathBuf) {
        self.message = None;
        let to = ctx.clone();
        self.read(ctx, move || Ok(Arc::new(Sheet::new(&to, Arc::new(measurement::load(&path)?)))));
    }

    /// Puts a measurement on the table, with its own shapes.
    fn lay(&mut self, ctx: &Context, sheet: Arc<Sheet>) {
        let created = sheet.measurement.created;
        let before = self.sheet.as_ref().map(|s| s.measurement.created);
        if before != Some(created) {
            let drafts = std::mem::replace(&mut self.drafts, self.shelf.remove(&created).unwrap_or_default());
            if let Some(before) = before {
                self.shelf.insert(before, drafts);
            }
            (self.searching, self.converting, self.realignment) = (None, None, None);
            let tool = self.canvas.tool;
            self.canvas = Canvas::default();
            self.canvas.tool = tool;
        }
        self.sheet = Some(sheet);
        if !self.drafts.searched {
            self.search(ctx);
        }
    }

    fn search(&mut self, ctx: &Context) {
        let Some(sheet) = &self.sheet else { return };
        let (measurement, sensitivity) = (sheet.measurement.clone(), self.sensitivity);
        match Job::start(ctx, move |watch| search(&measurement, sensitivity, &|| watch.cancel.load(Ordering::Relaxed))) {
            Ok(job) => self.searching = Some(job),
            Err(e) => self.message = Some((false, e)),
        }
    }

    /// Converts the shapes that changed, a batch at a time.
    fn start_conversions(&mut self, ctx: &Context, sheet: Arc<Sheet>) {
        let stale = self.drafts.list.iter().filter(|d| d.converted().is_none());
        let stale: Vec<_> = stale.map(|d| (d.key, d.revision, d.figure.clone())).collect();
        if self.converting.is_some() || stale.is_empty() {
            return;
        }
        let work = move |_: &super::Watch| stale.into_iter().map(|(key, revision, figure)| (key, revision, convert(&sheet.measurement.map, &figure))).collect();
        match Job::start(ctx, work) {
            Ok(job) => self.converting = Some(job),
            Err(e) => self.message = Some((false, e)),
        }
    }

    fn realign(&mut self, ctx: &Context, node: NodeId, surfaces: Vec<Surface>, image: [u32; 2]) {
        let Some(r) = &mut self.realignment else { return };
        let Some(old) = r.old.clone() else { return };
        r.message = None;
        let between = if r.phone_moved {
            let Some(m) = realign::between(&r.pickers[0].points, &r.pickers[1].points) else {
                r.message = Some(t!("facade.realign.bad_points"));
                return;
            };
            Some(m)
        } else {
            None
        };
        // The image had this place on the projector of the old measurement.
        let frame = Frame::new(old.measurement.map.projector, image);
        match Job::start(ctx, move |_| realign::realign(&old.measurement.map, frame, &surfaces, between)) {
            Ok(job) => r.job = Some((job, node)),
            Err(e) => r.message = Some(e),
        }
    }

    /// Answers of the threads.
    fn poll(&mut self, ctx: &Context) {
        let crashed = || t!("calibration.error.crashed");
        if let Some(answer) = self.reading.as_ref().and_then(Job::poll) {
            self.reading = None;
            match answer.unwrap_or_else(|| Err(crashed())) {
                Ok(sheet) => self.lay(ctx, sheet),
                Err(e) => self.message = Some((false, e)),
            }
        }
        if let Some(answer) = self.searching.as_ref().and_then(Job::poll) {
            self.searching = None;
            match answer {
                Some(found) => self.drafts.propose(&found),
                None => self.message = Some((false, crashed())),
            }
        }
        if let Some(answer) = self.converting.as_ref().and_then(Job::poll) {
            self.converting = None;
            for (key, revision, converted) in answer.unwrap_or_default() {
                if let Some(d) = self.drafts.get_mut(key) {
                    d.converted = Some((revision, converted));
                }
            }
        }
        let Some(r) = &mut self.realignment else { return };
        if let Some(answer) = r.reading.as_ref().and_then(Job::poll) {
            r.reading = None;
            match answer.unwrap_or_else(|| Err(crashed())) {
                Ok(sheet) => (r.old, r.pickers[0]) = (Some(sheet), Picker::default()),
                Err(e) => r.message = Some(e),
            }
        }
        if let Some((answer, node)) = r.job.as_ref().and_then(|(job, node)| Some((job.poll()?, *node))) {
            r.job = None;
            match answer {
                Some(result) => {
                    self.realignment = None;
                    self.bring(node, result);
                }
                None => r.message = Some(crashed()),
            }
        }
    }

    fn bring(&mut self, node: NodeId, result: Realigned) {
        let count = result.moved.len();
        self.drafts.bring(node, result.moved.into_iter().map(|m| (m.id, m.name, m.figure)));
        self.message = Some(if result.lost.is_empty() {
            (true, t!("facade.realign.done", n = count))
        } else {
            (count > 0, t!("facade.realign.partly_done", n = count, names = result.lost.join(", ")))
        });
    }

    // ---- writing -----------------------------------------------------------------------------

    fn plan(&self, target: &Target) -> Plan {
        let mut plan = Plan::default();
        let surfaces = target.surfaces.as_deref().unwrap_or_default();
        for d in &self.drafts.list {
            let list = match d.status(target.node, surfaces) {
                Status::Ready => &mut plan.new,
                Status::Corrected => &mut plan.corrected,
                Status::Proposed | Status::Written => continue,
            };
            match d.converted() {
                None => plan.waiting = true,
                Some(c) if c.complete() => list.push(d.key),
                Some(_) => plan.blocked.push(d.name.clone()),
            }
        }
        plan
    }

    /// Writes the kept shapes in the graph, in one undo step.
    fn place(&mut self, h: &mut History, target: &Target) {
        let Some(output) = target.output else { return };
        let plan = self.plan(target);
        let surfaces = target.surfaces.as_deref().unwrap_or_default();
        let mut keys = Vec::new();
        let mut items = Vec::new();
        for d in self.drafts.list.iter().filter(|d| plan.new.contains(&d.key) || plan.corrected.contains(&d.key)) {
            let Some((shape, cols, rows, points)) = d.converted().and_then(|c| c.surface(&d.figure, d.is_grid())) else { continue };
            let points = points.into_iter().map(|p| target.frame.to_output(p)).collect();
            keys.push(d.key);
            items.push(Item { name: d.name.clone(), target: d.target(target.node, surfaces), shape, cols, rows, points });
        }
        if items.is_empty() {
            return;
        }
        match place::write(h, output, target.node, &items) {
            Ok((node, ids)) => {
                for (key, id) in keys.iter().zip(ids) {
                    if let Some(d) = self.drafts.get_mut(*key) {
                        (d.linked, d.changed, d.missing) = (Some(Linked { node, id }), false, false);
                    }
                }
                self.goal = Goal { output: Some(output), node: Some(node), fresh: false };
                let name = h.graph().node(node).map(|n| n.name.clone()).unwrap_or_default();
                self.message = Some((true, t!("facade.placed", n = items.len(), node = name)));
                self.written = Some(h.graph().revision());
            }
            Err(e) => self.message = Some((false, e)),
        }
    }

    // ---- window ------------------------------------------------------------------------------

    fn contents(&mut self, ui: &mut Ui, h: &History, target: &Target, asked: &mut Asked) {
        let height = (ui.available_height() - theme::window_actions_height(ui)).min(HEIGHT);
        let gap = theme::SPACE_L;
        let left = vec2(ui.available_width() - SIDE_WIDTH - gap, height);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            let column = egui::Layout::top_down(egui::Align::Min);
            ui.allocate_ui_with_layout(left, column, |ui| {
                ui.set_min_size(left);
                ui.spacing_mut().item_spacing.x = theme::SPACE_M;
                if self.realignment.is_some() { self.photos(ui) } else { self.photo(ui, target) }
            });
            ui.allocate_ui_with_layout(vec2(SIDE_WIDTH, height), column, |ui| {
                ui.spacing_mut().item_spacing.x = theme::SPACE_M;
                let page = self.realignment.is_some();
                theme::scroll_list(ui, ("facade-side", page), |ui| if page { self.realign_panel(ui, target) } else { self.side_panel(ui, h, target, asked) });
            });
        });
        let plan = self.plan(target);
        theme::window_actions(ui, |ui| if self.realignment.is_some() { self.realign_actions(ui, target) } else { self.actions(ui, target, &plan, asked) });
    }

    /// The photo and its tools.
    fn photo(&mut self, ui: &mut Ui, target: &Target) {
        ui.horizontal(|ui| {
            let tools = [
                (t!("facade.tool.correct"), t!("facade.tool.correct_tooltip")),
                (t!("facade.tool.draw"), t!("facade.tool.draw_tooltip")),
            ];
            if let Some(i) = theme::segmented(ui, &tools, usize::from(self.canvas.tool == Tool::Draw)) {
                self.canvas.tool = if i == 1 { Tool::Draw } else { Tool::Correct };
                self.canvas.clicks.clear();
            }
            if ui.button(t!("facade.fit")).on_hover_text(t!("facade.fit_tooltip")).clicked() {
                self.canvas.view = Default::default();
            }
            ui.checkbox(&mut self.covered, t!("facade.covered")).on_hover_text(t!("facade.covered_tooltip"));
            if self.searching.is_some() || self.reading.is_some() {
                ui.spinner();
            }
        });
        let help = match (self.canvas.tool, self.canvas.clicks.len()) {
            (Tool::Correct, _) => t!("facade.help.correct"),
            (Tool::Draw, 0) => t!("facade.help.draw"),
            (Tool::Draw, n) => t!("facade.help.next_corner", n = n + 1),
        };
        let size = vec2(ui.available_width(), ui.available_height() - ui.text_style_height(&egui::TextStyle::Small) - 2.0 * theme::SPACE_S);
        let to = Destination { node: target.node, surfaces: target.surfaces.as_deref().unwrap_or_default() };
        match self.sheet.clone() {
            Some(sheet) => self.canvas.edit(ui, size, &sheet, self.covered, &mut self.drafts, to),
            None => {
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                let text = if self.reading.is_some() { t!("facade.reading") } else { t!("facade.no_measurement") };
                theme::paint_image_fit(ui.painter(), rect, 0.0, 1.0, None, &text);
            }
        }
        theme::window_note(ui, &help);
    }

    /// The old photo and the new one, side by side when points are to be matched.
    fn photos(&mut self, ui: &mut Ui) {
        let (Some(r), Some(new)) = (&mut self.realignment, &self.sheet) else { return };
        let note = ui.text_style_height(&egui::TextStyle::Small) + 2.0 * theme::SPACE_S;
        let size = vec2((ui.available_width() - theme::SPACE_M) / 2.0, ui.available_height() - note);
        ui.horizontal_top(|ui| match &r.old {
            Some(old) if r.phone_moved => {
                let [before, after] = &mut r.pickers;
                before.show(ui, size, old, &t!("facade.realign.old_photo"));
                after.show(ui, size, new, &t!("facade.realign.new_photo"));
            }
            old => {
                for (sheet, name) in [(old.as_ref(), t!("facade.realign.old_photo")), (Some(new), t!("facade.realign.new_photo"))] {
                    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    let ratio = sheet.map_or(1.0, |s| s.photo.aspect_ratio());
                    theme::paint_image_fit(ui.painter(), rect, 0.0, ratio, sheet.map(|s| s.photo.id()), &t!("facade.realign.choose_old"));
                    let at = rect.min + vec2(theme::SPACE_M, theme::SPACE_M);
                    theme::paint_overlay(ui.painter(), at, rect.width() - 2.0 * theme::SPACE_M, &[(name, theme::TEXT_HEADER)]);
                }
            }
        });
        theme::window_note(ui, &if r.phone_moved { t!("facade.realign.help_points") } else { t!("facade.realign.help_same") });
    }
}

/// What the user asked in this frame.
#[derive(Default)]
struct Asked {
    place: bool,
    select: Option<NodeId>,
}
