//! Alignment of a projector on a 3D model (`channels.projector_align`), with the mouse.
//!
//! Two places work on the same list of points:
//! - this window shows the model, that is the objects of the Render 3D the node drives. A click
//!   takes the vertex nearest to the pointer and gives it a number. The navigation is the one of
//!   the framing window; the left button takes points there, so the flight is on the right one;
//! - the mapping mode (see `mapping::crosses`) shows, on the output, a cross with the same number
//!   for each point, to put on the real place of the facade.
//!
//! With a camera measurement, the points can also be clicked on a photo of the facade (see
//! `photo`): the same pairs, written the same way.
//!
//! In between, [`status`] finds the projector again at each change, and [`shared`] carries the
//! selection and the lines of the model. The crosses and the lines are drawn by the interface
//! only: they never reach the engine textures, hence neither NDI, Spout nor an export.
//!
//! A heavy model does not stop the interface: it is copied a slice per frame, and a vertex is
//! looked for on another thread (see [`scene`]).

#[path = "projector_align/photo.rs"]
mod photo;
#[path = "projector_align/points.rs"]
pub mod points;
#[path = "projector_align/render.rs"]
mod render;
#[path = "projector_align/scene.rs"]
pub mod scene;
#[path = "projector_align/shared.rs"]
pub mod shared;
#[path = "projector_align/status.rs"]
pub mod status;

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use egui::{Align2, Color32, Context, FontId, Id, Key, Modifiers, PointerButton, Popup, Pos2, Rect, RichText, Sense, Stroke, Ui, UiBuilder, pos2, vec2};
use projekt_engine::geometry::Geometry;
use projekt_graph::camera::CameraSettings;
use projekt_graph::projector_solve::AlignPoint;
use projekt_graph::{Graph, NodeId};
use projekt_i18n::t;

use super::{Env, Input, Navigator, flight_cursor, gizmo};
use crate::{sync, theme};
use scene::{Analysis, Capture, Latest, Lens, Pointed, Scene, Vec3};
use shared::Shared;
use status::Status;

/// A window opened with an image whose proportions differ more than this from those of the node.
const SHAPE_TOLERANCE: f64 = 0.01;

/// The point a new vertex replaces: its number in the list, and its vertex when it was asked.
type Replaced = Option<(usize, Vec3)>;

/// Opens the window from the parameters panel: on the node itself, or on a Render 3D (which gets
/// its aligned projector if it has none).
pub fn open_button(ui: &mut Ui, window: &mut Window, kind: &str, node: NodeId) {
    let tooltip = match kind {
        points::KIND => t!("projector_align.open_tooltip"),
        points::RENDER => t!("projector_align.open_render_tooltip"),
        _ => return,
    };
    let label = format!("{} {}", egui_phosphor::regular::PROJECTOR_SCREEN, t!("projector_align.open"));
    if ui.button(label).on_hover_text(tooltip).clicked() {
        window.open(node);
    }
    ui.add_space(theme::SPACE_XS);
}

/// The model of an aligned projector, followed from frame to frame.
struct Model {
    capture: Capture,
    analyser: Latest<Arc<Scene>, Option<Analysis>>,
    analysis: Option<Analysis>,
}

impl Default for Model {
    fn default() -> Self {
        Self { capture: Capture::default(), analyser: Latest::new(scene::analyse), analysis: None }
    }
}

impl Model {
    /// Returns true when the lines of the model have changed.
    fn follow(&mut self, objects: Vec<Rc<Geometry>>) -> bool {
        if let Some(scene) = self.capture.follow(objects) {
            self.analyser.ask_only(scene);
        }
        let mut changed = false;
        while let Some(analysis) = self.analyser.poll() {
            self.analysis = analysis;
            changed = true;
        }
        changed
    }

    fn is_busy(&self) -> bool {
        self.capture.scene().is_none() || self.analyser.is_busy()
    }
}

/// State of the open window.
struct State {
    /// The aligned projector, or a Render 3D until its projector is known.
    node: NodeId,
    nav: Navigator,
    /// The camera of the view, in a scene where the model is the sphere of radius 1 at the origin.
    view: CameraSettings,
    maximized: bool,
    hover: Latest<Pointed, Option<Vec3>>,
    /// Place and camera of the last vertex asked under the pointer.
    hovered: Option<(Pos2, CameraSettings)>,
    under: Option<Vec3>,
    click: Latest<(Replaced, Pointed), (Replaced, Option<Vec3>)>,
    /// The next click gives another vertex to this point.
    replace: Replaced,
    /// The press in progress ended a flight: its click takes nothing.
    ended_flight: bool,
    /// The last click found no vertex.
    missed: bool,
    /// The last click replaced nothing: its vertex is already the point with this index.
    already: Option<usize>,
    captures: bool,
    grabbed: bool,
    view_rect: Option<Rect>,
    flight_pointer: Option<Pos2>,
    photo: photo::Mode,
}

impl State {
    fn new(node: NodeId) -> Self {
        Self {
            node,
            nav: Navigator::default(),
            view: CameraSettings { azimuth: 30.0, elevation: 20.0, distance: 3.4, fov: 40.0, ..Default::default() },
            maximized: false,
            hover: Latest::new(scene::pick),
            hovered: None,
            under: None,
            click: Latest::new(|(replaced, pointed)| (replaced, scene::pick(pointed))),
            replace: None,
            ended_flight: false,
            missed: false,
            already: None,
            captures: false,
            grabbed: false,
            view_rect: None,
            flight_pointer: None,
            photo: photo::Mode::default(),
        }
    }

    fn release_cursor(&mut self, ctx: &Context) {
        self.nav.reset();
        if self.grabbed {
            flight_cursor(ctx, false, None, &mut self.grabbed);
        }
        if self.captures {
            ctx.memory_mut(|m| m.surrender_focus(view_id()));
        }
    }
}

fn view_id() -> Id {
    Id::unique("projector_align_view")
}

/// The alignment window (one at a time), and the models it and the output need.
#[derive(Default)]
pub struct Window {
    state: Option<State>,
    models: BTreeMap<NodeId, Model>,
    /// The camera measurements of the project.
    photos: photo::Library,
    /// Objects of the renders without an engine.
    #[cfg(test)]
    objects: Vec<Rc<Geometry>>,
}

/// Change asked by the side column.
enum Ask {
    Select(usize),
    Toggle(usize),
    Remove(BTreeSet<usize>),
    Replace(usize),
    Unplace(usize),
    Fit((u32, u32)),
}

impl Window {
    pub fn open(&mut self, node: NodeId) {
        if self.state.as_ref().is_none_or(|s| s.node != node) {
            let maximized = self.state.take().is_some_and(|s| s.maximized);
            self.state = Some(State { maximized, ..State::new(node) });
        }
    }

    pub fn is_open(&self) -> bool {
        self.state.is_some()
    }

    /// Nodes to evaluate while the window is open: the objects are inputs of the render.
    pub fn nodes_to_evaluate(&self, g: &Graph) -> Vec<NodeId> {
        let Some(s) = &self.state else { return Vec::new() };
        points::render_of(g, s.node).into_iter().chain([s.node]).filter(|n| g.node(*n).is_some()).collect()
    }

    /// True while the view takes the keyboard: the shortcuts of the editor must not run.
    pub fn captures_keyboard(&self) -> bool {
        self.state.as_ref().is_some_and(|s| s.captures)
    }

    /// Objects of the Render 3D `render` as the engine has them.
    fn objects(&self, env: &Env<'_>, render: NodeId) -> Vec<Rc<Geometry>> {
        #[cfg(test)]
        if env.engine.is_none() {
            return self.objects.clone();
        }
        let Some(engine) = env.engine else { return Vec::new() };
        let found = points::objects_of(env.history.graph(), render).into_iter().filter_map(|n| engine.geometry(n));
        found.filter(|g| g.light.is_none()).cloned().collect()
    }

    /// Follows the models of the window and of the crosses on the output.
    fn follow_models(&mut self, ctx: &Context, env: &Env<'_>, shared: &Shared) {
        let opened = self.state.as_ref().map(|s| s.node);
        let on_output = shared.lock().crosses(Instant::now());
        let wanted: BTreeMap<NodeId, NodeId> =
            opened.into_iter().chain(on_output).filter_map(|n| Some((n, points::render_of(env.history.graph(), n)?))).collect();
        self.models.retain(|n, _| wanted.contains_key(n));
        shared.lock().wires.retain(|n, _| wanted.contains_key(n));
        for (node, render) in wanted {
            let objects = self.objects(env, render);
            let model = self.models.entry(node).or_default();
            if model.follow(objects) {
                let mut state = shared.lock();
                match &model.analysis {
                    Some(a) => state.wires.insert(node, a.wire.clone()),
                    None => state.wires.remove(&node),
                };
            }
            if model.is_busy() {
                ctx.request_repaint();
            }
        }
    }

    /// Draws the window and applies its changes, follows the model for the output. Returns the
    /// errors to report.
    pub fn show(&mut self, ctx: &Context, env: &mut Env<'_>) -> Vec<String> {
        let mut errors = Vec::new();
        let shared = Shared::of(ctx);
        if let Some(state) = &mut self.state {
            state.node = match projector(env, state.node) {
                Ok(node) => node,
                Err(e) => {
                    errors.extend(e);
                    if let Some(mut state) = self.state.take() {
                        state.release_cursor(ctx);
                    }
                    self.follow_models(ctx, env, &shared);
                    return errors;
                }
            };
        }
        self.follow_models(ctx, env, &shared);
        self.follow_measurements(ctx);
        let Some(mut state) = self.state.take() else { return errors };
        let model = self.models.get(&state.node);
        let name = env.history.graph().node(state.node).map(|n| n.name.clone()).unwrap_or_default();
        let mut open = true;
        let area = theme::work_area(ctx);
        let mut window = egui::Window::new(t!("projector_align.title", name = name))
            .id(Id::unique("projector_align_window"))
            .frame(theme::frame_window())
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .constrain_to(area)
            .pivot(Align2::CENTER_CENTER)
            .default_pos(area.center())
            .min_size(theme::FRAMING_MIN_SIZE.min(area.size()))
            .default_size(theme::FRAMING_SIZE.min(area.size()));
        if state.maximized {
            window = window.fixed_rect(area);
        }
        let library = &mut self.photos;
        window.show(ctx, |ui| Frame { state: &mut state, model, library, env, shared: &shared, errors: &mut errors }.ui(ui));
        if open {
            self.state = Some(state);
        } else {
            state.release_cursor(ctx);
        }
        errors
    }
}

/// The aligned projector the window works on when it was opened on `node`: the one of a Render 3D
/// is created if there is none. `Err` closes the window, with the reason when there is one.
fn projector(env: &mut Env<'_>, node: NodeId) -> Result<NodeId, Option<String>> {
    let g = env.history.graph();
    match g.node(node).map(|n| n.kind.as_str()) {
        Some(points::KIND) => return Ok(node),
        Some(points::RENDER) => {}
        _ => return Err(None),
    }
    if let Some(projector) = points::aligned_of(g, node) {
        return Ok(projector);
    }
    let [w, h] = g.resolution();
    let size = env.engine.and_then(|e| e.size(node)).unwrap_or((w, h));
    let (command, id) = points::create_command(g, node, size).ok_or(None)?;
    sync::apply(env.history, command, None).map(|_| id).map_err(Some)
}

/// One frame of the window.
struct Frame<'a, 'e> {
    state: &'a mut State,
    model: Option<&'a Model>,
    library: &'a mut photo::Library,
    env: &'a mut Env<'e>,
    shared: &'a Shared,
    errors: &'a mut Vec<String>,
}

impl Frame<'_, '_> {
    fn graph(&self) -> &Graph {
        self.env.history.graph()
    }

    fn edit(&mut self, change: impl FnOnce(&mut Vec<AlignPoint>)) {
        self.errors.extend(points::edit(self.env.history, self.state.node, None, change).err());
    }

    fn select(&self, i: usize) {
        self.shared.lock().select(self.state.node, BTreeSet::from([i]));
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.take_clicked();
        let node = self.state.node;
        let (list, unreadable) = match points::read(self.graph(), node) {
            Ok(list) => (list, None),
            Err(e) => (Vec::new(), Some(e)),
        };
        let status = self.shared.lock().status(self.env.history.graph(), node, &list);
        let selected = self.shared.lock().selected(node, list.len());
        if self.state.replace.is_some_and(|(i, model)| list.get(i).is_none_or(|p| p.model != model)) {
            self.state.replace = None;
        }

        self.toolbar(ui);
        // The view on the left, the points on the right, the controls under the view.
        let area = ui.available_rect_before_wrap();
        let side_width = theme::FRAMING_SIDE_WIDTH.min(area.width() / 2.0);
        let left = Rect::from_min_max(area.min, pos2(area.max.x - side_width - theme::GUTTER, area.max.y));
        let side = Rect::from_min_max(pos2(left.max.x + theme::GUTTER, area.min.y), area.max);
        let hint = if self.photo_on() { t!("projector_align.photo.hint") } else { t!("projector_align.hint") };
        let hint = ui.painter().layout(hint, FontId::proportional(theme::TEXT_SMALL), theme::TEXT_SOFT, left.width());
        let view = Rect::from_min_max(left.min, pos2(left.max.x, (left.max.y - hint.size().y - theme::SPACE_XS).max(left.min.y)));
        ui.painter().galley(pos2(left.min.x, view.max.y + theme::SPACE_XS), hint, theme::TEXT_SOFT);
        ui.allocate_rect(area, Sense::hover());

        let (model_view, photo_view) = self.photo_split(view);
        self.view(ui, model_view, &list, &status, &selected);
        if let Some(photo_view) = photo_view {
            self.photo_view(ui, photo_view, &list, &status, &selected);
        }

        let mut side_ui = ui.new_child(UiBuilder::new().max_rect(side));
        let ask = egui::ScrollArea::vertical().id_salt("projector_align_side").show(&mut side_ui, |ui| self.side(ui, &list, unreadable, &status, &selected)).inner;
        if let Some(ask) = ask {
            self.answer(ask, &list);
        }
        if self.shared.lock().is_solving(node) || self.state.click.is_busy() || self.state.hover.is_busy() {
            ui.ctx().request_repaint();
        }
    }

    /// Applies the vertices found since the last frame for the clicks.
    fn take_clicked(&mut self) {
        while let Some((replaced, found)) = self.state.click.poll() {
            self.state.missed = found.is_none();
            self.state.already = None;
            let Some(model) = found else { continue };
            let at = points::read(self.graph(), self.state.node).ok().and_then(|list| list.iter().position(|p| p.model == model));
            if let Some((i, before)) = replaced {
                self.state.replace = None;
                // Two points on the same vertex would say nothing more: nothing is replaced then.
                if at.is_none() {
                    self.edit(|list| {
                        if let Some(p) = list.get_mut(i).filter(|p| p.model == before) {
                            p.model = model;
                        }
                    });
                } else {
                    self.state.already = at;
                }
                self.select(at.unwrap_or(i));
                continue;
            }
            let mut number = at;
            if at.is_none() {
                self.edit(|list| {
                    number = Some(list.len());
                    list.push(AlignPoint { model, place: None, off: false });
                });
            }
            if let Some(i) = number {
                self.select(i);
            }
        }
    }

    fn answer(&mut self, ask: Ask, list: &[AlignPoint]) {
        match ask {
            Ask::Select(i) => self.select(i),
            Ask::Toggle(i) => self.edit(points::on_point(list, i, |p| p.off = !p.off)),
            Ask::Unplace(i) => {
                self.select(i);
                self.edit(points::on_point(list, i, |p| p.place = None));
            }
            Ask::Remove(doomed) => {
                self.edit(points::without(list, doomed));
                self.shared.lock().select(self.state.node, BTreeSet::new());
            }
            Ask::Replace(i) => {
                self.select(i);
                self.state.replace = list.get(i).map(|p| (i, p.model));
            }
            Ask::Fit(size) => {
                let command = points::size_command(self.state.node, size);
                self.errors.extend(sync::apply(self.env.history, command, None).err());
            }
        }
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            let (icon, tip) = if self.state.maximized {
                (egui_phosphor::regular::CORNERS_IN, t!("framing.restore"))
            } else {
                (egui_phosphor::regular::CORNERS_OUT, t!("framing.maximize"))
            };
            if theme::icon_button(ui, icon, &tip).clicked() {
                self.state.maximized = !self.state.maximized;
            }
            if ui.button(format!("{} {}", egui_phosphor::regular::CROSSHAIR, t!("projector_align.recenter"))).on_hover_text(t!("projector_align.recenter_tooltip")).clicked() {
                self.state.view = State::new(self.state.node).view;
            }
            wire_button(ui, self.shared);
            ui.separator();
            let shown = self.shared.lock().crosses(Instant::now()) == Some(self.state.node);
            let (text, color) = if shown { (t!("projector_align.crosses_shown"), theme::OK) } else { (t!("projector_align.crosses_hidden"), theme::TEXT_SOFT) };
            ui.add(egui::Label::new(RichText::new(text).size(theme::TEXT_SMALL).color(color)).wrap());
        });
    }

    /// The model, its numbered points, and the pointer over them.
    fn view(&mut self, ui: &mut Ui, view: Rect, list: &[AlignPoint], status: &Status, selected: &BTreeSet<usize>) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let response = ui.interact(view, view_id(), Sense::click_and_drag());
        let painter = ui.painter_at(view);
        painter.rect_filled(view, theme::RADIUS_SMALL, theme::BACKGROUND_HOLLOW);
        let ready = self.model.and_then(|m| Some((m, m.capture.scene()?, m.analysis.as_ref()?)));
        let Some((model, scene, analysis)) = ready else {
            self.state.nav.reset();
            flight_cursor(&ctx, false, None, &mut self.state.grabbed);
            self.keyboard(&ctx, false);
            let text = match self.model {
                None => t!("projector_align.no_render"),
                Some(m) if m.capture.objects().is_empty() => t!("projector_align.no_object"),
                Some(m) if m.is_busy() => t!("projector_align.reading"),
                Some(_) => t!("projector_align.no_object"),
            };
            let galley = painter.layout(text, FontId::proportional(theme::TEXT_BODY), theme::TEXT_SOFT, view.width() - 2.0 * theme::SPACE_XL);
            painter.galley(view.center() - galley.size() / 2.0, galley, theme::TEXT_SOFT);
            return;
        };

        let gizmo_area = gizmo::rect(view);
        let on_gizmo = !self.state.nav.flying && ctx.pointer_hover_pos().is_some_and(|p| gizmo_area.contains(p));
        let mut input = Input::read(&ctx, &response, self.state.nav.flying, &mut self.state.flight_pointer);
        self.shortcuts(&ctx, &mut input, list, selected);
        self.buttons(&ctx, &response, &mut input, on_gizmo);
        let before = self.state.view;
        let (moved, step) = self.state.nav.step(&before, &input, now);
        self.state.view = moved;
        let flying = self.state.nav.flying;
        let mut gizmo_active = false;

        // The model first: the gizmo and the numbers are over it.
        let aspect = f64::from(view.width() / view.height().max(1.0));
        let lens = Lens::new(&self.state.view, aspect).placed(analysis.center, analysis.radius);
        self.paint_model(&painter, view, model, analysis, &lens);
        if !flying {
            let g = gizmo::show(ui, gizmo_area, &self.state.view, view.height());
            if let Some(s) = g.settings {
                self.state.view = s;
            }
            gizmo_active = g.active;
        }

        // The vertex under the pointer, and the one clicked.
        let pointer = response.hover_pos().filter(|_| !flying && !on_gizmo && !gizmo_active && !response.dragged());
        let place = |p: Pos2| Pointed {
            scene: scene.clone(),
            lens,
            size: [f64::from(view.width()), f64::from(view.height())],
            at: [f64::from(p.x - view.min.x), f64::from(p.y - view.min.y)],
        };
        while let Some(found) = self.state.hover.poll() {
            self.state.under = found;
        }
        match pointer {
            Some(p) => {
                let asked = (p, self.state.view);
                if self.state.hovered != Some(asked) {
                    self.state.hovered = Some(asked);
                    self.state.hover.ask_only(place(p));
                }
            }
            None => (self.state.hovered, self.state.under) = (None, None),
        }
        if response.clicked()
            && !std::mem::take(&mut self.state.ended_flight)
            && let Some(p) = pointer.or(response.interact_pointer_pos())
            && !on_gizmo
        {
            self.state.missed = false;
            self.state.already = None;
            self.state.click.ask((self.state.replace, place(p)));
        }

        self.paint_points(&painter, view, &lens, list, status, selected);
        let mut lines = Vec::new();
        if let Some((i, _)) = self.state.replace {
            lines.push((t!("projector_align.replacing", point = i + 1), theme::ACCENT));
        }
        if self.state.click.is_busy() {
            lines.push((t!("projector_align.searching"), theme::TEXT_SOFT));
        } else if self.state.missed {
            lines.push((t!("projector_align.missed"), theme::WARNING));
        } else if let Some(point) = self.state.already {
            lines.push((t!("projector_align.already", point = point + 1), theme::WARNING));
        }
        if flying {
            lines.push((t!("framing.flying", speed = format!("{:.2}", self.state.nav.speed)), theme::TEXT));
        }
        if !lines.is_empty() {
            theme::paint_overlay(&painter, view.left_top() + vec2(theme::SPACE_M, theme::SPACE_M), gizmo_area.left() - view.left() - 2.0 * theme::SPACE_M, &lines);
        }

        self.state.view_rect = Some(view);
        self.keyboard(&ctx, self.state.nav.wants_keyboard(input.hovered && !input.typing) || response.dragged());
        flight_cursor(&ctx, flying, self.state.view_rect, &mut self.state.grabbed);
        if step.active || self.state.captures || self.state.view != before {
            ctx.request_repaint();
        }
    }

    /// Keys of the view besides those of the navigation. They work on the pointer being over it,
    /// where the shortcuts of the editor do not run.
    fn shortcuts(&mut self, ctx: &Context, input: &mut Input, list: &[AlignPoint], selected: &BTreeSet<usize>) {
        if self.state.nav.flying || !input.hovered || input.typing || Popup::is_any_open(ctx) {
            return;
        }
        let (redo, undo, delete, escape) = ctx.input_mut(|i| {
            let redo = i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z) || i.consume_key(Modifiers::COMMAND, Key::Y);
            (redo, i.consume_key(Modifiers::COMMAND, Key::Z), i.consume_key(Modifiers::NONE, Key::Delete), i.consume_key(Modifiers::NONE, Key::Escape))
        });
        // A shortcut is not a movement (the releases still count).
        if input.ctrl {
            input.keys.retain(|(_, pressed, _)| !pressed);
        }
        let done = if redo {
            self.env.history.redo()
        } else if undo {
            self.env.history.undo()
        } else {
            Ok(None)
        };
        self.errors.extend(done.err().map(|e| e.to_string()));
        if delete && !selected.is_empty() {
            self.answer(Ask::Remove(selected.clone()), list);
        }
        if escape && self.state.replace.take().is_none() {
            self.shared.lock().select(self.state.node, BTreeSet::new());
        }
    }

    /// The buttons of this view for the navigation: the right one flies (any button ends a flight
    /// that goes on by itself), the left one takes a vertex or, dragged, turns around the model.
    fn buttons(&mut self, ctx: &Context, response: &egui::Response, input: &mut Input, on_gizmo: bool) {
        let (pressed, secondary_pressed, down, released) = ctx.input(|i| {
            (i.pointer.primary_pressed(), i.pointer.secondary_pressed(), i.pointer.secondary_down(), i.pointer.button_released(PointerButton::Secondary))
        });
        if pressed {
            self.state.ended_flight = self.state.nav.flying;
        }
        input.right_pressed = pressed || (secondary_pressed && self.state.nav.sticky);
        input.left_pressed = secondary_pressed && !on_gizmo;
        input.left_down = down;
        input.left_released = released;
        if !self.state.nav.flying && response.dragged_by(PointerButton::Primary) {
            input.middle_drag = Some(response.drag_delta());
            input.middle_down = true;
        }
    }

    /// The view takes the keyboard while it is `wanted`, and gives it back afterwards.
    fn keyboard(&mut self, ctx: &Context, wanted: bool) {
        let id = view_id();
        if wanted {
            ctx.memory_mut(|m| {
                m.request_focus(id);
                m.set_focus_lock_filter(id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true });
            });
        } else if self.state.captures {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
        self.state.captures = wanted;
    }

    fn paint_model(&self, painter: &egui::Painter, view: Rect, model: &Model, analysis: &Analysis, lens: &Lens) {
        let drawn = self.env.engine.zip(crate::gpu::surface_format()).filter(|_| view.is_positive());
        if let Some((engine, format)) = drawn {
            let to_center = scene::distance(lens.eye(), analysis.center);
            let r = analysis.radius * 1.01;
            let (near, far) = ((to_center - r).max(to_center.max(r) * 1e-3), to_center + r);
            let light = lens.forward().map(|v| v as f32);
            let picture = render::Picture::new(engine.device(), model.capture.objects(), Some(analysis.wire.clone()), lens.matrix(near, far), light, view, format);
            painter.add(eframe::egui_wgpu::Callback::new_paint_callback(view, picture));
        } else {
            paint_wire(painter, view, lens, &analysis.wire, Stroke::new(theme::STROKE, theme::TEXT_SOFT));
        }
    }

    fn paint_points(&self, painter: &egui::Painter, view: Rect, lens: &Lens, list: &[AlignPoint], status: &Status, selected: &BTreeSet<usize>) {
        let at = |p: Vec3| lens.image(p).map(|q| on_rect(view, q));
        if let Some(q) = self.state.under.and_then(at) {
            painter.circle_stroke(q, theme::HANDLE_RADIUS + theme::HANDLE_RING_GAP, Stroke::new(theme::STROKE_STRONG + theme::HANDLE_HALO, Color32::from_black_alpha(200)));
            painter.circle_stroke(q, theme::HANDLE_RADIUS + theme::HANDLE_RING_GAP, Stroke::new(theme::STROKE_STRONG, theme::ACCENT));
        }
        for (i, p) in list.iter().enumerate() {
            let Some(q) = at(p.model) else { continue };
            paint_number(painter, q, i, point_color(p, status.suspect() == Some(i)), selected.contains(&i));
        }
    }

    /// Side column: what the alignment is worth, then the points.
    fn side(&mut self, ui: &mut Ui, list: &[AlignPoint], unreadable: Option<String>, status: &Status, selected: &BTreeSet<usize>) -> Option<Ask> {
        let mut ask = None;
        theme::window_section(ui, &t!("projector_align.state"), true);
        if let Some(e) = unreadable {
            ui.colored_label(theme::ERROR_TEXT, e);
            return None;
        }
        for (text, color) in status.lines() {
            ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
        }
        ask = self.shape_notice(ui).or(ask);
        if self.model.is_some_and(|m| m.capture.left_out) {
            ui.add(egui::Label::new(RichText::new(t!("projector_align.left_out")).color(theme::WARNING)).wrap());
        }
        self.photo_section(ui);
        theme::window_section(ui, &t!("projector_align.points"), false);
        if list.is_empty() {
            theme::window_note(ui, &t!("projector_align.empty"));
        }
        for (i, p) in list.iter().enumerate() {
            theme::row_from_right(ui, |ui| {
                if theme::icon_button(ui, egui_phosphor::regular::TRASH, &t!("projector_align.remove")).clicked() {
                    ask = Some(Ask::Remove(BTreeSet::from([i])));
                }
                let again = theme::icon_button(ui, egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE, &t!("projector_align.redo"));
                Popup::menu(&again).show(|ui| {
                    if ui.button(t!("projector_align.redo_vertex")).clicked() {
                        ask = Some(Ask::Replace(i));
                    }
                    if ui.add_enabled(p.place.is_some(), egui::Button::new(t!("projector_align.redo_place"))).clicked() {
                        ask = Some(Ask::Unplace(i));
                    }
                });
                let (icon, tip) = if p.off { (egui_phosphor::regular::EYE_SLASH, t!("projector_align.enable")) } else { (egui_phosphor::regular::EYE, t!("projector_align.disable")) };
                if theme::icon_button(ui, icon, &tip).clicked() {
                    ask = Some(Ask::Toggle(i));
                }
                let suspect = status.suspect() == Some(i);
                let (text, color) = point_state(p, status.error(i), suspect);
                // The number on the left, its state on the right.
                let number = RichText::new((i + 1).to_string()).color(color);
                let row = egui::Button::selectable(selected.contains(&i), number).right_text(RichText::new(text).color(color)).min_size(vec2(ui.available_width(), 0.0));
                let row = ui.add(row);
                let row = if suspect { row.on_hover_text(t!("projector_align.suspect_tooltip")) } else { row };
                if row.clicked() {
                    ask = Some(Ask::Select(i));
                }
            });
        }
        ask
    }

    /// The node must know the proportions of the image: said when they are not those of the render.
    fn shape_notice(&self, ui: &mut Ui) -> Option<Ask> {
        let render = points::render_of(self.graph(), self.state.node)?;
        let (w, h) = self.env.engine?.size(render).filter(|(w, h)| *w > 0 && *h > 0)?;
        let o = points::options(self.graph(), self.state.node);
        let (image, node) = (f64::from(w) / f64::from(h), o.width / o.height);
        if (image / node - 1.0).abs() <= SHAPE_TOLERANCE {
            return None;
        }
        ui.add(egui::Label::new(RichText::new(t!("projector_align.shape", width = o.width, height = o.height, w = w, h = h)).color(theme::WARNING)).wrap());
        ui.button(t!("projector_align.shape_fit", w = w, h = h)).clicked().then_some(Ask::Fit((w, h)))
    }
}

/// Button showing or hiding the lines of the model over the output.
pub fn wire_button(ui: &mut Ui, shared: &Shared) {
    let on = !shared.lock().wire_off;
    let label = format!("{} {}", egui_phosphor::regular::CUBE, t!("projector_align.wire"));
    if ui.add(egui::Button::selectable(on, label).frame_when_inactive(true)).on_hover_text(t!("projector_align.wire_tooltip")).clicked() {
        shared.lock().wire_off = on;
    }
}

/// Error of a point, or why it has none, and its color.
pub fn point_state(p: &AlignPoint, error: Option<f64>, suspect: bool) -> (String, Color32) {
    if p.off {
        (t!("projector_align.point_off"), theme::TEXT_SOFT)
    } else if p.place.is_none() {
        (t!("projector_align.point_to_place"), theme::ACCENT)
    } else {
        let color = if suspect { theme::WARNING } else { theme::TEXT };
        (error.map(|e| format!("{e:.1} px")).unwrap_or_else(|| if suspect { t!("projector_align.point_suspect") } else { t!("projector_align.point_placed") }), color)
    }
}

/// Color of a point: suspect, set aside, still to place, or placed.
pub fn point_color(p: &AlignPoint, suspect: bool) -> Color32 {
    if p.off {
        theme::TEXT_SOFT
    } else if suspect {
        theme::WARNING
    } else if p.place.is_none() {
        theme::ACCENT
    } else {
        theme::OK
    }
}

fn on_rect(r: Rect, q: [f64; 2]) -> Pos2 {
    pos2(r.min.x + (q[0] * f64::from(r.width())) as f32, r.min.y + (q[1] * f64::from(r.height())) as f32)
}

/// A vertex, with its number beside it.
fn paint_number(p: &egui::Painter, at: Pos2, i: usize, color: Color32, selected: bool) {
    p.circle_filled(at, theme::HANDLE_RADIUS + theme::HANDLE_HALO, Color32::from_black_alpha(220));
    p.circle_filled(at, theme::HANDLE_RADIUS, color);
    if selected {
        p.circle_stroke(at, theme::HANDLE_RADIUS + theme::HANDLE_RING_GAP, Stroke::new(theme::STROKE_STRONG, Color32::WHITE));
    }
    let galley = p.layout_no_wrap((i + 1).to_string(), FontId::proportional(theme::TEXT_BODY), color);
    let band = Rect::from_min_size(at + vec2(theme::SPACE_M, -theme::SPACE_M) - vec2(0.0, galley.size().y), galley.size() + vec2(2.0 * theme::SPACE_XS, 0.0));
    p.rect_filled(band, theme::RADIUS_SMALL, theme::OVERLAY);
    p.galley(band.min + vec2(theme::SPACE_XS, 0.0), galley, color);
}

/// The lines of a model seen through `lens`, over the image that covers `image`.
pub fn paint_wire(p: &egui::Painter, image: Rect, lens: &Lens, wire: &scene::Wire, stroke: Stroke) {
    let lines = wire.segments.iter().filter_map(|s| {
        let [a, b] = lens.segment(s[0].map(f64::from), s[1].map(f64::from))?;
        Some(egui::Shape::line_segment([on_rect(image, a), on_rect(image, b)], stroke))
    });
    let dots = wire.dots.iter().filter_map(|d| {
        let q = lens.image(d.map(f64::from)).filter(|q| q.iter().all(|v| (0.0..=1.0).contains(v)))?;
        Some(egui::Shape::circle_filled(on_rect(image, q), stroke.width, stroke.color))
    });
    p.extend(lines.chain(dots).collect::<Vec<_>>());
}

#[cfg(test)]
#[path = "projector_align/tests.rs"]
mod tests;
