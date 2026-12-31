//! Mapping mode: aligning the projection directly on the projected image, with the mouse on the
//! output window (and the keyboard). Handles are drawn over the image by the interface only:
//! they never reach the engine textures, hence neither NDI, Spout nor an export.
//!
//! Assumption: the handles use the coordinates of the output of the targeted node. A node that
//! transforms the image after it would shift the alignment (the banner says so, without blocking).
//!
//! Every edit goes through the history. A whole gesture (press, drag, release) shares one key,
//! so it is a single undo step; so is a burst of arrow keys (a held key with its repeats, or presses
//! less than [`NUDGE_BURST_GAP`] apart). Presses further apart, insertions and removals are steps of
//! their own. An arrow that moves nothing (no selection, or a handle at its limit) writes nothing.
//!
//! The surfaces of `texture.surfaces` are edited all together: see [`surfaces`] and [`surfaces_view`].
//! The points of `channels.projector_align` are crosses over the image it drives: see [`crosses`].

pub(crate) mod chain;
mod crosses;
mod geometry;
mod model;
mod snap;
pub(crate) mod surfaces;
mod surfaces_view;

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use egui::{Color32, Key, Modifiers, PointerButton, Pos2, Rect, RichText, Stroke, Ui, vec2};
use projekt_graph::{Command, Graph, History, NodeId, ParamValue};

use crate::{sync, theme};
pub use chain::{KINDS, output_of, targets};
use chain::{SURFACES, default_target, shifted_after, shifting_node};
use geometry::{LINE_TOLERANCE, inside, mire_lines, nearest_segment, pixel_step, to_normalized, toggle};
use model::{MAX_POLYGON, MIN_POLYGON, Model, Shape};

const ARROWS: [Key; 4] = [Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown];
/// Longest pause between two arrow presses of one burst (one undo step); a longer one starts a new step.
pub const NUDGE_BURST_GAP: Duration = Duration::from_millis(600);

/// A drag in progress: positions at the press, so the offset never accumulates.
#[derive(Debug, Clone)]
struct Drag {
    node: NodeId,
    base: Model,
    start: [f32; 2],
    key: String,
    moved: bool,
}

/// Where the handles are shown and edited: the output window, or the image of the viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Surface {
    #[default]
    Output,
    Viewer,
}

#[derive(Debug, Clone, Copy)]
struct Controls {
    rect: Rect,
    corner: usize,
}

impl Default for Controls {
    fn default() -> Self {
        Self { rect: Rect::ZERO, corner: 0 }
    }
}

/// State of the mode (one output at a time, edited on one surface).
#[derive(Default)]
pub struct Mapping {
    output: Option<NodeId>,
    surface: Surface,
    target: Option<NodeId>,
    /// Calibration pattern instead of the image.
    pub mire: bool,
    selection: BTreeSet<usize>,
    drag: Option<Drag>,
    /// Selection rectangle in progress: start (screen) and whether it adds to the selection.
    frame: Option<(Pos2, bool)>,
    /// Counter of gestures: shared by the writes of a drag, never reset (history keys stay unique).
    gesture: u64,
    /// Burst of arrow keys in progress: its node, history key (one undo step for the burst) and the
    /// last time an arrow moved or was held.
    nudge_burst: Option<(NodeId, String, Instant)>,
    /// The keys belonged to the mode on the previous frame of the viewer (see [`Mapping::viewer_keys`]).
    keys_owned: bool,
    /// Editing of the surfaces, when the target is a `texture.surfaces`.
    surfaces: surfaces::Editor,
    /// Crosses being dragged, when the target is a `channels.projector_align`.
    crosses: Option<crosses::Drag>,
    /// Cross whose context menu was asked.
    cross_menu: Option<usize>,
    /// Surface chosen in each node of surfaces, shared with the parameters panel and kept when the
    /// mode ends (`None`: deselected).
    chosen: BTreeMap<NodeId, Option<u32>>,
    /// Controls over the output window: their rectangle on the previous frame, and the place they
    /// took among the corners of the window.
    controls: Controls,
}

/// What a frame of the mode asks of the application.
#[derive(Default)]
pub struct Outcome {
    pub errors: Vec<String>,
    pub quit: bool,
    /// Node to select in the editor (the one that shifts the alignment).
    pub select: Option<NodeId>,
}

impl Mapping {
    pub fn is_active(&self, output: NodeId) -> bool {
        self.output == Some(output)
    }

    pub fn active_output(&self) -> Option<NodeId> {
        self.output
    }

    /// The surface the handles are on (meaningful while the mode is active).
    pub fn surface(&self) -> Surface {
        self.surface
    }

    /// True when the handles of `output` are on `surface`.
    pub fn shows_on(&self, output: NodeId, surface: Surface) -> bool {
        self.is_active(output) && self.surface == surface
    }

    /// Enters the mode on `output`, its handles on `surface`. `selected`: the nodes selected in the editor.
    pub fn start(&mut self, g: &Graph, output: NodeId, selected: &[NodeId], surface: Surface) {
        self.stop();
        self.output = Some(output);
        self.surface = surface;
        let selected = crate::framing::projector_align::points::with_aligned(g, selected);
        self.target = default_target(&targets(g, output), &selected);
    }

    pub fn stop(&mut self) {
        self.output = None;
        self.mire = false;
        self.target = None;
        self.selection.clear();
        self.drag = None;
        self.frame = None;
        self.nudge_burst = None;
        self.keys_owned = false;
        self.surfaces.reset();
        self.crosses = None;
        self.cross_menu = None;
    }

    /// Keyboard of the mode on the viewer, to call before [`Mapping::show`]. When no widget has
    /// the focus, egui gives it on Tab to the first widget of the frame (the menu bar) and moves it
    /// on an arrow key: the mode would lose its keys after the first Tab. While the keys belonged
    /// to the mode on the previous frame, a focus taken by one of these keys is given back and the
    /// pending move cancelled. Returns whether the keys belong to the mode (no widget focused).
    pub fn viewer_keys(&mut self, ctx: &egui::Context) -> bool {
        let navigation = ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(e, egui::Event::Key { key, pressed: true, modifiers, .. }
                    if (*key == Key::Tab || ARROWS.contains(key)) && !modifiers.ctrl && !modifiers.alt && !modifiers.command)
            })
        });
        if self.keys_owned && navigation {
            ctx.memory_mut(|m| {
                if let Some(id) = m.focused() {
                    m.surrender_focus(id);
                }
                m.move_focus(egui::FocusDirection::None);
            });
        }
        self.keys_owned = ctx.memory(|m| m.focused().is_none());
        self.keys_owned
    }

    /// Bar of the mode above the viewer image: the target, the test pattern state, the keys, the
    /// controls of the target and the warning of a node that shifts the alignment. Wrapped to the
    /// width of the viewer.
    pub fn viewer_bar(&mut self, ui: &mut Ui, h: &mut History) -> Outcome {
        let mut out = Outcome::default();
        if self.output.is_none() {
            return out;
        }
        let name = self.target_name(h.graph());
        let surfaces = self.surfaces_target(h.graph());
        let crosses = self.crosses_target(h.graph());
        ui.horizontal_wrapped(|ui| {
            match &name {
                Some(n) => ui.label(RichText::new(projekt_i18n::t!("mapping.target", target = n)).strong()),
                None => ui.label(RichText::new(projekt_i18n::t!("mapping.no_target")).color(theme::WARNING)),
            };
            if self.mire {
                theme::state_tag(ui, &projekt_i18n::t!("mapping.banner_mire"), theme::ACCENT, &projekt_i18n::t!("mapping.mire_tooltip"));
            }
            if let Some(node) = surfaces {
                out.errors.extend(self.surface_controls(ui, h, node).err());
            }
            if crosses.is_some() {
                self.cross_controls(ui);
            }
            let keys = match (surfaces, crosses) {
                (Some(_), _) => projekt_i18n::t!("mapping.surfaces.keys"),
                (_, Some(_)) => projekt_i18n::t!("projector_align.keys"),
                _ => projekt_i18n::t!("mapping.keys"),
            };
            let keys = ui.label(RichText::new(keys).size(theme::TEXT_SMALL).color(theme::TEXT_SOFT));
            if surfaces.is_some() {
                keys.on_hover_text(projekt_i18n::t!("mapping.surfaces.keys_tooltip"));
            }
        });
        if let Some(node) = self.shifting(h.graph()) {
            ui.horizontal_wrapped(|ui| {
                ui.add(egui::Label::new(RichText::new(projekt_i18n::t!("mapping.warning_after")).color(theme::WARNING)).wrap());
                out.select = select_button(ui, h.graph(), node);
            });
        }
        out
    }

    fn target_name(&self, g: &Graph) -> Option<String> {
        self.target.and_then(|t| g.node(t)).map(|n| n.name.clone())
    }

    /// The target, when it is a node of surfaces.
    fn surfaces_target(&self, g: &Graph) -> Option<NodeId> {
        self.target.filter(|t| g.node(*t).is_some_and(|n| n.kind == SURFACES))
    }

    /// The node after the target that shifts the alignment, if there is one.
    fn shifting(&self, g: &Graph) -> Option<NodeId> {
        let (output, target) = self.output.zip(self.target)?;
        shifted_after(g, output, target).then(|| shifting_node(g, output, target)).flatten()
    }

    pub fn target(&self) -> Option<NodeId> {
        self.target
    }

    /// True while the mode edits the surfaces of `node`, its choice being made.
    fn editing(&self, node: NodeId) -> bool {
        self.output.is_some() && self.target == Some(node) && self.surfaces.started
    }

    /// The chosen surface of `node`, whose list is `surfaces`. By default, the top one; none once
    /// the chosen one is gone.
    pub fn chosen_surface(&self, node: NodeId, surfaces: &[projekt_graph::surfaces::Surface]) -> Option<u32> {
        let found = |id: u32| surfaces.iter().any(|s| s.id == id);
        if self.editing(node) {
            return self.surfaces.active.filter(|id| found(*id));
        }
        match self.chosen.get(&node) {
            Some(id) => id.filter(|id| found(*id)),
            None => surfaces::top(surfaces),
        }
    }

    /// Chooses a surface of `node`: the handles of the mode follow.
    pub fn choose_surface(&mut self, node: NodeId, id: Option<u32>) {
        self.chosen.insert(node, id);
        if self.output.is_some() && self.target == Some(node) && (!self.surfaces.started || self.surfaces.active != id) {
            self.surfaces.restore(id);
        }
    }

    /// The selected points of the chosen surface of `node`, while the mode edits it.
    pub fn surface_points(&self, node: NodeId) -> BTreeSet<usize> {
        if self.editing(node) { self.surfaces.points.clone() } else { BTreeSet::new() }
    }

    /// Selects points of the surface `id` of `node`, which becomes the chosen one.
    pub fn choose_points(&mut self, node: NodeId, id: u32, points: BTreeSet<usize>) {
        self.choose_surface(node, Some(id));
        if self.editing(node) {
            self.surfaces.points = points;
        }
    }

    /// Runs an action of the mode on the chosen surface of `node`, asked from the panel.
    pub fn run_on_surface(&mut self, h: &mut History, node: NodeId, surfaces: &[projekt_graph::surfaces::Surface], action: surfaces::Action) -> Result<(), String> {
        let mut editor = surfaces::Editor::default();
        editor.restore(self.chosen_surface(node, surfaces));
        let done = editor.run(h, node, action);
        if done.is_ok() {
            // After a removal, nothing is chosen: a second one does not take another surface.
            self.choose_surface(node, editor.active);
        }
        done
    }

    /// Keeps the choice of the mode, for the panel and for the next use of the mode.
    fn keep_choice(&mut self, node: NodeId) {
        if self.surfaces.started {
            self.chosen.insert(node, self.surfaces.active);
        }
    }

    /// Tab: the next target, cyclically.
    pub fn next_target(&mut self, g: &Graph) {
        let Some(output) = self.output else { return };
        let all = targets(g, output);
        if all.is_empty() {
            return self.set_target(None);
        }
        let at = self.target.and_then(|t| all.iter().position(|x| *x == t));
        self.set_target(Some(all[at.map_or(0, |i| (i + 1) % all.len())]));
    }

    fn set_target(&mut self, t: Option<NodeId>) {
        if self.target != t {
            self.surfaces.reset();
        }
        self.target = t;
        self.selection.clear();
        self.drag = None;
        self.crosses = None;
        self.cross_menu = None;
        self.frame = None;
        self.nudge_burst = None;
    }

    fn next_key(&mut self, node: NodeId) -> String {
        self.gesture += 1;
        format!("mapping:{}:{}", node.0, self.gesture)
    }

    /// Starts moving the selection from the pointer position `start` (normalized frame).
    fn begin_drag(&mut self, node: NodeId, base: Model, start: [f32; 2]) {
        self.nudge_burst = None;
        let key = self.next_key(node);
        self.drag = Some(Drag { node, base, start, key, moved: false });
    }

    /// Follows the pointer (normalized frame): one history entry for the whole drag.
    pub fn drag_to(&mut self, h: &mut History, pointer: [f32; 2]) -> Result<(), String> {
        let Some(d) = self.drag.as_mut() else { return Ok(()) };
        let delta = [pointer[0] - d.start[0], pointer[1] - d.start[1]];
        if !d.moved && delta == [0.0, 0.0] {
            return Ok(());
        }
        d.moved = true;
        let Some(node) = h.graph().node(d.node).cloned() else { return Ok(()) };
        let cmd = d.base.moved(&self.selection, delta).command(&node);
        sync::apply(h, cmd, Some(&d.key)).map(|_| ())
    }

    /// Moves the selection by `delta` (normalized frame) at time `now`. The nudges of one burst of
    /// arrow keys share a history key, so the whole burst is a single undo step: the burst goes on
    /// while the presses are at most [`NUDGE_BURST_GAP`] apart (see also [`Mapping::track_burst`]).
    /// A nudge that moves nothing (empty selection, handles at their limit) writes nothing.
    fn nudge(&mut self, h: &mut History, node: NodeId, delta: [f32; 2], now: Instant) -> Result<(), String> {
        let Some(n) = h.graph().node(node).cloned() else { return Ok(()) };
        let Some(model) = Model::read(&n) else { return Ok(()) };
        let selection: BTreeSet<usize> = self.selection.iter().copied().filter(|i| *i < model.points.len()).collect();
        let cmd = model.moved(&selection, delta).command(&n);
        if matches!(&cmd, Command::Batch(v) if v.is_empty()) {
            return Ok(());
        }
        let key = self.burst_key(node, now);
        sync::apply(h, cmd, Some(&key)).map(|_| ())
    }

    /// History key of an arrow press at time `now`: the one of the burst in progress, or a new one.
    fn burst_key(&mut self, node: NodeId, now: Instant) -> String {
        match &mut self.nudge_burst {
            Some((b, k, last)) if *b == node && now.saturating_duration_since(*last) <= NUDGE_BURST_GAP => {
                *last = now;
                k.clone()
            }
            _ => {
                self.gesture += 1;
                let k = format!("nudge:{}:{}", node.0, self.gesture);
                self.nudge_burst = Some((node, k.clone(), now));
                k
            }
        }
    }

    /// Follows the keyboard each frame at time `now`. The burst of arrow keys ends once no arrow is
    /// held and something else happens (a click, another key). While an arrow is held without a new
    /// press (waiting for the key repeat), the burst is kept alive, so a held key stays one step
    /// whatever the repeat delay. Any other edit of the history also closes the undo step on its own.
    fn track_burst(&mut self, arrows_held: bool, fresh_press: bool, other_action: bool, now: Instant) {
        if !arrows_held && other_action {
            self.nudge_burst = None;
        } else if arrows_held
            && !fresh_press
            && let Some((_, _, last)) = &mut self.nudge_burst
        {
            *last = now;
        }
    }

    /// A burst of arrows ends at the first other action once no arrow is held, or after a pause.
    fn follow_burst(&mut self, ui: &Ui, now: Instant) {
        let (arrows_held, fresh_press, other_action) = ui.input(|i| {
            let held = ARROWS.iter().any(|k| i.key_down(*k));
            let fresh = i.events.iter().any(|e| matches!(e, egui::Event::Key { key, pressed: true, repeat: false, .. } if ARROWS.contains(key)));
            let other = i.pointer.any_pressed()
                || i.events.iter().any(|e| matches!(e, egui::Event::Key { key, pressed: true, .. } if !ARROWS.contains(key)));
            (held, fresh, other)
        });
        self.track_burst(arrows_held, fresh_press, other_action, now);
    }

    /// Inserts a point of the outline of a mask in segment `seg`, at position `t` along it.
    pub fn insert_point(&mut self, h: &mut History, node: NodeId, seg: usize, t: f32) -> Result<(), String> {
        let Some(n) = h.graph().node(node).cloned() else { return Ok(()) };
        let Some(m) = Model::read(&n).filter(|m| m.shape == Shape::Polygon && m.points.len() < MAX_POLYGON) else { return Ok(()) };
        let Some(&(a, b)) = m.segments().get(seg) else { return Ok(()) };
        let (pa, pb) = (m.points[a], m.points[b]);
        let p = [pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t];
        let mut points = m.points.clone();
        points.insert(a + 1, p);
        self.nudge_burst = None;
        self.selection = BTreeSet::from([a + 1]);
        sync::apply(h, Command::SetParam { node, param: "points".into(), value: ParamValue::Points(points) }, None).map(|_| ())
    }

    /// Removes points of a mask outline (three at least stay).
    pub fn remove_points(&mut self, h: &mut History, node: NodeId, indices: &BTreeSet<usize>) -> Result<(), String> {
        let Some(n) = h.graph().node(node).cloned() else { return Ok(()) };
        let Some(m) = Model::read(&n).filter(|m| m.shape == Shape::Polygon) else { return Ok(()) };
        let kept: Vec<[f32; 2]> = m.points.iter().enumerate().filter(|(i, _)| !indices.contains(i)).map(|(_, p)| *p).collect();
        if kept.len() < MIN_POLYGON || kept.len() == m.points.len() {
            return Ok(());
        }
        self.selection.clear();
        self.nudge_burst = None;
        sync::apply(h, Command::SetParam { node, param: "points".into(), value: ParamValue::Points(kept) }, None).map(|_| ())
    }

    /// One frame of the mode on its surface (output window or viewer): keys, pointer, drawing.
    /// `area`: the surface (whole window, or viewer panel); `image`: the rectangle the image covers
    /// in it (letterbox excluded); `size`: pixels of the output. `keyboard`: the keys belong to the
    /// mode (false while a text field of the interface has the keyboard).
    pub fn show(&mut self, ui: &mut Ui, area: Rect, image: Rect, size: (u32, u32), h: &mut History, keyboard: bool) -> Outcome {
        let mut out = Outcome::default();
        let Some(output) = self.output else { return out };
        if self.surface == Surface::Output {
            // The buttons over the image are for the mouse: Tab and the arrows stay with the mode.
            self.viewer_keys(ui.ctx());
        }
        // Escape closes an open menu first.
        let menu_open = egui::Popup::is_any_open(ui.ctx());
        let (tab, mire, escape) = if keyboard {
            ui.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::Tab), i.consume_key(Modifiers::NONE, Key::G), !menu_open && i.consume_key(Modifiers::NONE, Key::Escape)))
        } else {
            (false, false, false)
        };
        if escape {
            out.quit = true;
            return out;
        }
        if mire {
            self.mire = !self.mire;
        }
        if tab {
            self.next_target(h.graph());
        }
        let all = targets(h.graph(), output);
        if self.target.is_none_or(|t| !all.contains(&t)) {
            self.set_target(all.first().copied());
        }
        let model = self.target.and_then(|t| h.graph().node(t)).and_then(Model::read);

        if self.mire {
            let p = ui.painter();
            p.rect_filled(image, 0.0, Color32::BLACK);
            for [a, b] in mire_lines(image) {
                p.line_segment([a, b], Stroke::new(theme::STROKE, Color32::WHITE));
            }
            p.rect_stroke(image, 0.0, Stroke::new(theme::MIRE_OUTLINE, Color32::WHITE), egui::StrokeKind::Inside);
        }
        // On the viewer, the same information is in the bar above the image (`viewer_bar`).
        let covered = if self.surface == Surface::Output { self.output_bar(ui, area, image, h, &mut out) } else { Rect::NOTHING };
        if let Some(node) = self.surfaces_target(h.graph()) {
            self.show_surfaces(ui, area, image, size, covered, h, node, keyboard, &mut out);
            return out;
        }
        if let Some(node) = self.crosses_target(h.graph()) {
            self.show_crosses(ui, area, image, size, h, node, keyboard, &mut out);
            return out;
        }
        let (Some(target), Some(model)) = (self.target, model) else { return out };
        if let Some(d) = &self.drag
            && d.node != target
        {
            self.drag = None;
        }
        self.selection.retain(|i| *i < model.points.len());

        let screen = model.screen(image);
        // The pointer counts only over the surface, and not under another window or panel above it.
        let over = ui.rect_contains_pointer(area);
        let (pos, pressed, down, double, secondary, shift, command, delete) = ui.input(|i| {
            (
                i.pointer.hover_pos().or(i.pointer.latest_pos()),
                over && i.pointer.button_pressed(PointerButton::Primary),
                i.pointer.button_down(PointerButton::Primary),
                over && i.pointer.button_double_clicked(PointerButton::Primary),
                over && i.pointer.button_clicked(PointerButton::Secondary),
                i.modifiers.shift,
                i.modifiers.command,
                keyboard && i.key_pressed(Key::Delete),
            )
        });
        let now = Instant::now();
        self.follow_burst(ui, now);
        let hover = if over || self.drag.is_some() { pos.and_then(|p| model.pick(image, &screen, p)) } else { None };
        let segments = model.segments();
        let on_segment = if hover.is_none() { pos.and_then(|p| nearest_segment(&screen, &segments, p, LINE_TOLERANCE)) } else { None };

        // Pointer.
        if self.drag.is_some() {
            if down {
                if let Some(p) = pos
                    && let Err(e) = self.drag_to(h, to_normalized(image, p))
                {
                    out.errors.push(e);
                }
            } else {
                self.drag = None;
            }
        } else if let Some((start, additive)) = self.frame {
            if !down {
                if let Some(p) = pos {
                    let picked = inside(&screen, Rect::from_two_pos(start, p));
                    if additive {
                        self.selection.extend(picked);
                    } else {
                        self.selection = picked.into_iter().collect();
                    }
                }
                self.frame = None;
            }
        } else if pressed && let Some(p) = pos {
            if let Some(i) = hover {
                if shift {
                    toggle(&mut self.selection, i);
                } else if !self.selection.contains(&i) {
                    self.selection = BTreeSet::from([i]);
                }
                if self.selection.contains(&i) {
                    self.begin_drag(target, model.clone(), to_normalized(image, p));
                }
            } else if let Some((k, _)) = on_segment {
                let (a, b) = segments[k];
                self.selection = if matches!(model.shape, Shape::Grid { .. }) { BTreeSet::from([a, b]) } else { (0..model.points.len()).collect() };
                self.begin_drag(target, model.clone(), to_normalized(image, p));
            } else {
                self.frame = Some((p, shift));
                if !shift {
                    self.selection.clear();
                }
            }
        }
        if double && model.shape == Shape::Polygon && hover.is_none() && let Some((k, t)) = on_segment {
            self.drag = None;
            if let Err(e) = self.insert_point(h, target, k, t) {
                out.errors.push(e);
            }
        }
        // Removal: right click on a point, or Delete (the point under the pointer, else the selection).
        if model.shape == Shape::Polygon && self.drag.is_none() {
            let doomed: Option<BTreeSet<usize>> = if secondary {
                hover.map(|i| BTreeSet::from([i]))
            } else if delete {
                Some(hover.map(|i| BTreeSet::from([i])).unwrap_or_else(|| self.selection.clone()))
            } else {
                None
            };
            if let Some(d) = doomed
                && let Err(e) = self.remove_points(h, target, &d)
            {
                out.errors.push(e);
            }
        }
        // Arrows: one output pixel, Shift ten times finer.
        if keyboard && !command && self.drag.is_none() {
            let step = pixel_step(size, shift);
            let dir = arrows(ui);
            if dir != [0.0, 0.0]
                && let Err(e) = self.nudge(h, target, [dir[0] * step[0], dir[1] * step[1]], now)
            {
                out.errors.push(e);
            }
        }

        // Drawing, from the model as it is after this frame's edits.
        let model = h.graph().node(target).and_then(Model::read).unwrap_or(model);
        self.draw(ui, area, image, &model, hover);
        if let (Some((start, _)), Some(p)) = (self.frame, pos) {
            draw_selection_frame(ui, Rect::from_two_pos(start, p));
        }
        // Repaint only while something moves: a gesture, a hovered handle, a key or a change of target.
        let keys = ui.input(|i| !i.keys_down.is_empty() || i.events.iter().any(|e| matches!(e, egui::Event::Key { .. })));
        if tab || mire || down || pressed || self.drag.is_some() || self.frame.is_some() || hover.is_some() || keys {
            ui.ctx().request_repaint();
        }
        out
    }

    fn draw(&self, ui: &Ui, area: Rect, image: Rect, model: &Model, hover: Option<usize>) {
        let p = ui.painter().with_clip_rect(area);
        let halo = Stroke::new(theme::STROKE_ACCENT + theme::HANDLE_HALO, Color32::from_black_alpha(200));
        let line = Stroke::new(theme::STROKE_ACCENT, Color32::WHITE);
        let screen = model.screen(image);
        if model.shape == Shape::Blend {
            for i in 0..4 {
                let [a, b] = model.blend_line(image, i);
                let lit = self.selection.contains(&i) || hover == Some(i);
                p.line_segment([a, b], halo);
                p.line_segment([a, b], if lit { Stroke::new(theme::STROKE_STRONG, theme::ACCENT) } else { line });
            }
        } else {
            for (a, b) in model.segments() {
                p.line_segment([screen[a], screen[b]], halo);
                p.line_segment([screen[a], screen[b]], line);
            }
        }
        for (i, q) in screen.iter().enumerate() {
            let (selected, lit) = (self.selection.contains(&i), hover == Some(i));
            let r = if lit { theme::HANDLE_RADIUS + theme::STROKE_STRONG } else { theme::HANDLE_RADIUS };
            p.circle_filled(*q, r + theme::HANDLE_HALO, Color32::from_black_alpha(220));
            p.circle_filled(*q, r, if selected { theme::ACCENT } else { Color32::WHITE });
            if lit && !selected {
                p.circle_stroke(*q, r + theme::HANDLE_RING_GAP, Stroke::new(theme::STROKE_ACCENT, theme::ACCENT));
            }
        }
    }

    /// Help of the mode over the output window (the viewer has its bar instead), then under it the
    /// controls of the target and the button to select a node that shifts the alignment. They go to
    /// another corner of the window rather than cover a handle. Returns the part they cover.
    fn output_bar(&mut self, ui: &mut Ui, area: Rect, image: Rect, h: &mut History, out: &mut Outcome) -> Rect {
        let surfaces = self.surfaces_target(h.graph());
        let shifting = self.shifting(h.graph());
        let crosses = self.crosses_target(h.graph());
        let banner = self.banner(ui, area, h.graph(), surfaces.is_some(), shifting.is_some());
        if surfaces.is_none() && crosses.is_none() && shifting.is_none() {
            return banner;
        }
        // The places the controls can take, the first one under the text. They stay where they are
        // during a gesture, and while the pointer is on them.
        let inner = area.shrink(theme::SPACE_L);
        let below = Rect::from_min_max(egui::pos2(inner.left(), banner.bottom() + theme::SPACE_XS), inner.max);
        let size = self.controls.rect.size();
        let places = [egui::Align2::LEFT_TOP, egui::Align2::RIGHT_TOP, egui::Align2::LEFT_BOTTOM, egui::Align2::RIGHT_BOTTOM].map(|a| a.align_size_within_rect(size, below));
        let busy = self.drag.is_some() || self.crosses.is_some() || self.surfaces.gesture.is_some() || ui.input(|i| i.pointer.latest_pos().is_some_and(|p| self.controls.rect.contains(p))) || egui::Popup::is_any_open(ui.ctx());
        if !busy {
            let handles = match (surfaces, crosses) {
                (Some(node), _) => self.surface_handles(h, node, area, image),
                (_, Some(node)) => self.cross_handles(h.graph(), node, image),
                _ => self.target.and_then(|t| h.graph().node(t)).and_then(Model::read).map(|m| m.screen(image)).unwrap_or_default(),
            };
            self.controls.corner = clear_place(&places, &handles);
        }
        // On its own layer: a click on a button does not reach the handles under it.
        let bar = egui::Area::new(egui::Id::unique("mapping-controls")).order(egui::Order::Middle).fixed_pos(places[self.controls.corner].min).constrain_to(area).show(ui.ctx(), |ui| {
            egui::Frame::new().fill(theme::OVERLAY).corner_radius(theme::RADIUS_SMALL).inner_margin(theme::margin(theme::SPACE_XS)).show(ui, |ui| {
                ui.set_max_width(area.width() - 2.0 * theme::SPACE_L);
                ui.horizontal(|ui| {
                    if let Some(node) = surfaces {
                        out.errors.extend(self.surface_controls(ui, h, node).err());
                    }
                    if crosses.is_some() {
                        self.cross_controls(ui);
                    }
                    if let Some(node) = shifting {
                        out.select = select_button(ui, h.graph(), node);
                    }
                });
            });
        });
        self.controls.rect = bar.response.rect;
        if self.controls.corner == 0 { banner.union(self.controls.rect) } else { banner }
    }

    /// Text of the bar over the output window: the target and the keys, the test pattern state,
    /// the warning of a node that shifts the alignment. Wrapped to the width of the window, in the
    /// top left corner. Returns its rectangle.
    fn banner(&self, ui: &Ui, area: Rect, g: &Graph, surfaces: bool, shifted: bool) -> Rect {
        let crosses = self.crosses_target(g);
        let text = match self.target_name(g) {
            Some(n) if surfaces => projekt_i18n::t!("mapping.surfaces.banner", target = n),
            Some(n) if crosses.is_some() => projekt_i18n::t!("projector_align.banner", target = n),
            Some(n) => projekt_i18n::t!("mapping.banner", target = n),
            None => projekt_i18n::t!("mapping.banner_none"),
        };
        let mut lines = vec![(text, theme::TEXT)];
        lines.extend(crosses.into_iter().flat_map(|node| self.cross_lines(ui.ctx(), g, node)));
        if self.mire {
            lines.push((projekt_i18n::t!("mapping.banner_mire"), theme::ACCENT));
        }
        if shifted {
            lines.push((projekt_i18n::t!("mapping.warning_after"), theme::WARNING));
        }
        let at = area.min + vec2(theme::SPACE_L, theme::SPACE_L);
        theme::paint_overlay(ui.painter(), at, area.width() - 2.0 * theme::SPACE_L, &lines)
    }
}

/// The first of `places` that leaves every handle free to be grabbed; the first one if there is none.
fn clear_place(places: &[Rect], handles: &[Pos2]) -> usize {
    let reach = theme::SPACE_2XL;
    places.iter().position(|r| !handles.iter().any(|p| r.expand(reach).contains(*p))).unwrap_or(0)
}

/// Direction of the arrow keys pressed this frame, on each axis.
fn arrows(ui: &Ui) -> [f32; 2] {
    ui.input(|i| {
        let k = |key| i.key_pressed(key) as i32 as f32;
        [k(Key::ArrowRight) - k(Key::ArrowLeft), k(Key::ArrowDown) - k(Key::ArrowUp)]
    })
}

fn draw_selection_frame(ui: &Ui, r: Rect) {
    ui.painter().rect_filled(r, 0.0, theme::ACCENT.gamma_multiply(0.15));
    ui.painter().rect_stroke(r, 0.0, Stroke::new(theme::STROKE, theme::ACCENT), egui::StrokeKind::Inside);
}

/// Button that selects `node`, which shifts the alignment: the node when it is clicked.
fn select_button(ui: &mut Ui, g: &Graph, node: NodeId) -> Option<NodeId> {
    let name = g.node(node).map(|n| n.name.clone()).unwrap_or_default();
    let label = projekt_i18n::t!("mapping.select_shifting", name = name);
    ui.button(label).on_hover_text(projekt_i18n::t!("mapping.select_shifting_tooltip")).clicked().then_some(node)
}

#[cfg(test)]
mod tests {
    use super::*;
    use projekt_graph::{Command, Graph, History};

    fn add(h: &mut History, kind: &str) -> NodeId {
        sync::apply(h, Command::AddNode { kind: kind.into(), position: [0.0, 0.0], name: None }, None).unwrap().unwrap()
    }

    fn points(h: &History, n: NodeId) -> Vec<[f32; 2]> {
        match h.graph().node(n).unwrap().params.get("points") {
            Some(ParamValue::Points(p)) => p.clone(),
            _ => panic!("points"),
        }
    }

    fn selected(ids: &[usize]) -> BTreeSet<usize> {
        ids.iter().copied().collect()
    }

    /// One frame with a button before the viewer (the menu bar), then the keyboard of the mode.
    fn viewer_frame(ctx: &egui::Context, m: &mut Mapping, key: Option<Key>) -> bool {
        let event = key.map(|key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
        let input = egui::RawInput { events: event.into_iter().collect(), ..Default::default() };
        let mut owned = false;
        let mut output = ctx.run_ui(input, |ui| {
            let _ = ui.button("menu");
            owned = m.viewer_keys(ui.ctx());
        });
        output.textures_delta.clear();
        owned
    }

    #[test]
    fn tab_and_arrows_stay_with_the_mode_on_the_viewer() {
        let ctx = egui::Context::default();
        let mut m = Mapping::default();
        assert!(viewer_frame(&ctx, &mut m, None));
        for key in [Key::Tab, Key::ArrowRight, Key::Tab, Key::ArrowDown, Key::Tab] {
            assert!(viewer_frame(&ctx, &mut m, Some(key)), "{key:?} gave the focus to the menu");
            assert!(viewer_frame(&ctx, &mut m, None), "focus moved after {key:?}");
        }
        // A widget focused on purpose (a text field) keeps the keyboard.
        let id = egui::Id::unique("field");
        ctx.memory_mut(|mem| mem.request_focus(id));
        assert!(!m.viewer_keys(&ctx));
    }

    #[test]
    fn dragging_a_grid_point_is_one_history_entry() {
        let mut h = History::new(Graph::new());
        let n = add(&mut h, "texture.grid_warp");
        let before = points(&h, n);
        let model = Model::read(h.graph().node(n).unwrap()).unwrap();
        let mut m = Mapping::default();
        m.selection = selected(&[4]);
        m.begin_drag(n, model, [0.5, 0.5]);
        for k in 1..=5 {
            m.drag_to(&mut h, [0.5 + 0.02 * k as f32, 0.5 - 0.01 * k as f32]).unwrap();
        }
        let after = points(&h, n);
        assert!((after[4][0] - 0.6).abs() < 1e-5 && (after[4][1] - 0.45).abs() < 1e-5, "{:?}", after[4]);
        assert_eq!(after[3], before[3]);
        // One undo restores the grid (and the node is still there).
        h.undo().unwrap();
        assert_eq!(points(&h, n), before);
        assert!(h.graph().node(n).is_some());
    }

    #[test]
    fn dragging_a_mask_point_is_one_history_entry_and_a_click_writes_nothing() {
        let mut h = History::new(Graph::new());
        let n = add(&mut h, "texture.mask_shape");
        let before = points(&h, n);
        let model = Model::read(h.graph().node(n).unwrap()).unwrap();
        let mut m = Mapping::default();
        m.selection = selected(&[0]);
        m.begin_drag(n, model.clone(), [0.25, 0.25]);
        m.drag_to(&mut h, [0.25, 0.25]).unwrap();
        // No move yet: only the node creation is in the history.
        h.undo().unwrap();
        assert!(h.graph().node(n).is_none());
        h.redo().unwrap();
        m.begin_drag(n, model, [0.25, 0.25]);
        m.drag_to(&mut h, [0.3, 0.3]).unwrap();
        m.drag_to(&mut h, [0.1, 0.2]).unwrap();
        let p0 = points(&h, n)[0];
        assert!((p0[0] - 0.1).abs() < 1e-5 && (p0[1] - 0.2).abs() < 1e-5, "{p0:?}");
        h.undo().unwrap();
        assert_eq!(points(&h, n), before);
    }

    #[test]
    fn two_gestures_are_two_entries() {
        let mut h = History::new(Graph::new());
        let n = add(&mut h, "texture.corner_pin");
        let mut m = Mapping::default();
        m.selection = selected(&[0]);
        for _ in 0..2 {
            let model = Model::read(h.graph().node(n).unwrap()).unwrap();
            m.begin_drag(n, model, [0.0, 0.0]);
            m.drag_to(&mut h, [0.1, 0.1]).unwrap();
            m.drag = None;
        }
        // Second gesture moved from the first result.
        let tl = |h: &History| match h.graph().node(n).unwrap().params.get("top_left") {
            Some(ParamValue::Vec2(v)) => *v,
            _ => [0.0, 0.0],
        };
        assert!((tl(&h)[0] - 0.2).abs() < 1e-5);
        h.undo().unwrap();
        assert!((tl(&h)[0] - 0.1).abs() < 1e-5);
    }

    #[test]
    fn multiple_selection_moves_together() {
        let mut h = History::new(Graph::new());
        let n = add(&mut h, "texture.corner_pin");
        let model = Model::read(h.graph().node(n).unwrap()).unwrap();
        let moved = model.moved(&selected(&[0, 1]), [0.1, 0.2]);
        assert_eq!(moved.points[0], [0.1, 0.2]);
        assert_eq!(moved.points[1], [1.1, 0.2]);
        assert_eq!(moved.points[2], model.points[2]);
    }

    #[test]
    fn edge_blend_lines_stay_on_their_axis_and_range() {
        let mut h = History::new(Graph::new());
        let n = add(&mut h, "texture.edge_blend");
        let model = Model::read(h.graph().node(n).unwrap()).unwrap();
        let moved = model.moved(&selected(&[0, 1, 2, 3]), [0.9, 0.9]);
        assert_eq!(moved.points[0], [0.5, 0.5]);
        assert_eq!(moved.points[1], [1.0, 0.5]);
        assert_eq!(moved.points[2], [0.5, 0.5]);
        assert_eq!(moved.points[3], [0.5, 1.0]);
        let cmd = model.moved(&selected(&[0]), [0.2, 0.0]).command(h.graph().node(n).unwrap());
        assert!(matches!(&cmd, Command::Batch(v) if v.len() == 1));
    }

    #[test]
    fn mask_insert_and_remove_keep_three_points() {
        let mut h = History::new(Graph::new());
        let n = add(&mut h, "texture.mask_shape");
        let mut m = Mapping::default();
        m.insert_point(&mut h, n, 0, 0.5).unwrap();
        let p = points(&h, n);
        assert_eq!(p.len(), 5);
        assert_eq!(p[1], [0.5, 0.25]);
        m.remove_points(&mut h, n, &selected(&[1])).unwrap();
        assert_eq!(points(&h, n).len(), 4);
        m.remove_points(&mut h, n, &selected(&[0])).unwrap();
        assert_eq!(points(&h, n).len(), 3);
        // At the minimum: refused.
        m.remove_points(&mut h, n, &selected(&[0])).unwrap();
        assert_eq!(points(&h, n).len(), 3);
    }

    /// Injected clock: `ms(t0, x)` is `x` milliseconds after `t0`.
    fn ms(t0: Instant, x: u64) -> Instant {
        t0 + Duration::from_millis(x)
    }

    #[test]
    fn arrows_move_one_output_pixel_and_shift_a_tenth() {
        let mut h = History::new(Graph::new());
        let n = add(&mut h, "texture.corner_pin");
        let mut m = Mapping::default();
        m.selection = selected(&[2]);
        let t0 = Instant::now();
        let step = pixel_step((1000, 500), false);
        m.nudge(&mut h, n, step, t0).unwrap();
        let v = |h: &History| match h.graph().node(n).unwrap().params.get("bottom_right") {
            Some(ParamValue::Vec2(v)) => *v,
            _ => panic!(),
        };
        assert!((v(&h)[0] - 1.001).abs() < 1e-6 && (v(&h)[1] - 1.002).abs() < 1e-6);
        // A click between the two: two bursts, two undo steps.
        m.track_burst(false, false, true, ms(t0, 50));
        m.nudge(&mut h, n, pixel_step((1000, 500), true), ms(t0, 100)).unwrap();
        assert!((v(&h)[0] - 1.0011).abs() < 1e-6);
        h.undo().unwrap();
        assert!((v(&h)[0] - 1.001).abs() < 1e-6);
    }

    #[test]
    fn a_burst_of_close_arrows_is_one_undo_step() {
        let mut h = History::new(Graph::new());
        let n = add(&mut h, "texture.corner_pin");
        let br = |h: &History| match h.graph().node(n).unwrap().params.get("bottom_right") {
            Some(ParamValue::Vec2(v)) => *v,
            _ => panic!(),
        };
        let before = br(&h);
        let mut m = Mapping::default();
        m.selection = selected(&[2]);
        let t0 = Instant::now();
        let step = pixel_step((1000, 500), false);
        // A held arrow: first press, a repeat delay longer than the gap (key still down), then repeats.
        m.track_burst(true, true, false, t0);
        m.nudge(&mut h, n, step, t0).unwrap();
        m.track_burst(true, false, false, ms(t0, 400));
        m.track_burst(true, false, false, ms(t0, 800));
        for k in 0..4 {
            m.nudge(&mut h, n, step, ms(t0, 850 + 30 * k)).unwrap();
        }
        // Released, then taps close together with nothing in between.
        m.track_burst(false, false, false, ms(t0, 1000));
        m.nudge(&mut h, n, step, ms(t0, 1300)).unwrap();
        // A key held while something else happens keeps the burst too.
        m.track_burst(true, false, true, ms(t0, 1400));
        m.nudge(&mut h, n, step, ms(t0, 1500)).unwrap();
        assert!((br(&h)[0] - (before[0] + 0.007)).abs() < 1e-5);
        // Released, then another action: the burst is over, the next nudge is a new step.
        m.track_burst(false, false, true, ms(t0, 1600));
        m.nudge(&mut h, n, step, ms(t0, 1700)).unwrap();
        h.undo().unwrap();
        assert!((br(&h)[0] - (before[0] + 0.007)).abs() < 1e-5);
        h.undo().unwrap();
        assert_eq!(br(&h), before);
        // The node creation is still there: the burst was a single entry.
        assert!(h.graph().node(n).is_some());
        h.undo().unwrap();
        assert!(h.graph().node(n).is_none());
    }

    #[test]
    fn two_arrows_far_apart_are_two_undo_steps() {
        let mut h = History::new(Graph::new());
        let n = add(&mut h, "texture.corner_pin");
        let br = |h: &History| match h.graph().node(n).unwrap().params.get("bottom_right") {
            Some(ParamValue::Vec2(v)) => *v,
            _ => panic!(),
        };
        let before = br(&h);
        let mut m = Mapping::default();
        m.selection = selected(&[2]);
        let t0 = Instant::now();
        let step = pixel_step((1000, 500), false);
        let gap = NUDGE_BURST_GAP.as_millis() as u64;
        // Two separate taps, nothing in between but a pause longer than the gap.
        m.track_burst(true, true, false, t0);
        m.nudge(&mut h, n, step, t0).unwrap();
        m.track_burst(false, false, false, ms(t0, 100));
        m.track_burst(true, true, false, ms(t0, gap + 200));
        m.nudge(&mut h, n, step, ms(t0, gap + 200)).unwrap();
        assert!((br(&h)[0] - (before[0] + 0.002)).abs() < 1e-5);
        h.undo().unwrap();
        assert!((br(&h)[0] - (before[0] + 0.001)).abs() < 1e-5);
        h.undo().unwrap();
        assert_eq!(br(&h), before);
        assert!(h.graph().node(n).is_some());
    }

    #[test]
    fn an_arrow_that_moves_nothing_writes_nothing() {
        let mut h = History::new(Graph::new());
        let n = add(&mut h, "texture.edge_blend");
        let mut m = Mapping::default();
        let t0 = Instant::now();
        // No selection: no entry, no revision.
        let revision = h.graph().revision();
        m.nudge(&mut h, n, [0.01, 0.0], t0).unwrap();
        assert_eq!(h.graph().revision(), revision);
        assert!(m.nudge_burst.is_none());
        // The left line pushed to its limit, then pushed further: the second press writes nothing.
        m.selection = selected(&[0]);
        m.nudge(&mut h, n, [-1.0, 0.0], ms(t0, 2000)).unwrap();
        let revision = h.graph().revision();
        let burst = m.nudge_burst.clone();
        m.nudge(&mut h, n, [-1.0, 0.0], ms(t0, 4000)).unwrap();
        assert_eq!(h.graph().revision(), revision);
        assert_eq!(m.nudge_burst, burst);
        // Only the node creation (and at most the first push) is in the history.
        if burst.is_some() {
            h.undo().unwrap();
        }
        h.undo().unwrap();
        assert!(h.graph().node(n).is_none());
        assert!(!h.can_undo());
    }

    #[test]
    fn stop_hides_the_mire() {
        let mut m = Mapping::default();
        m.mire = true;
        m.stop();
        assert!(!m.mire);
    }

    #[test]
    fn a_burst_ends_on_another_edit_or_target() {
        let mut h = History::new(Graph::new());
        let a = add(&mut h, "texture.corner_pin");
        let b = add(&mut h, "texture.corner_pin");
        let mut m = Mapping::default();
        m.selection = selected(&[0]);
        let t0 = Instant::now();
        let step = pixel_step((100, 100), false);
        m.nudge(&mut h, a, step, t0).unwrap();
        // Another node: its own key, even inside the same burst.
        m.nudge(&mut h, b, step, ms(t0, 10)).unwrap();
        m.nudge(&mut h, a, step, ms(t0, 20)).unwrap();
        let tl = |h: &History, n: NodeId| match h.graph().node(n).unwrap().params.get("top_left") {
            Some(ParamValue::Vec2(v)) => *v,
            _ => panic!(),
        };
        h.undo().unwrap();
        assert!((tl(&h, a)[0] - 0.01).abs() < 1e-5);
        assert!((tl(&h, b)[0] - 0.01).abs() < 1e-5);
        // After an undo, the same burst key starts a new entry instead of merging into the one below.
        m.nudge(&mut h, a, step, ms(t0, 30)).unwrap();
        h.undo().unwrap();
        assert!((tl(&h, a)[0] - 0.01).abs() < 1e-5);
        assert!((tl(&h, b)[0] - 0.01).abs() < 1e-5);
    }

    #[test]
    fn targets_are_ordered_from_the_output_and_default_follows_the_selection() {
        let mut h = History::new(Graph::new());
        let a = add(&mut h, "texture.grid_warp");
        let b = add(&mut h, "texture.corner_pin");
        let out = add(&mut h, "output.screen");
        let link = |h: &mut History, from: NodeId, to: NodeId, p: &str| {
            let c = Command::Connect { from: (from, "output".into()), to: (to, p.into()) };
            sync::apply(h, c, None).unwrap();
        };
        link(&mut h, a, b, "input");
        link(&mut h, b, out, "input");
        let t = targets(h.graph(), out);
        assert_eq!(t, vec![b, a]);
        assert_eq!(default_target(&t, &[]), Some(b));
        assert_eq!(default_target(&t, &[a]), Some(a));
        assert_eq!(default_target(&t, &[out]), Some(b));
        let mut m = Mapping::default();
        m.start(h.graph(), out, &[a], Surface::Output);
        assert_eq!(m.target(), Some(a));
        m.next_target(h.graph());
        assert_eq!(m.target(), Some(b));
        m.next_target(h.graph());
        assert_eq!(m.target(), Some(a));
        // The corner pin is after the grid: the grid's alignment is shifted.
        assert!(shifted_after(h.graph(), out, a));
        assert!(!shifted_after(h.graph(), out, b));
    }

    #[test]
    fn the_output_of_a_node_is_the_first_one_downstream() {
        let mut h = History::new(Graph::new());
        let a = add(&mut h, "texture.corner_pin");
        let alone = add(&mut h, "texture.corner_pin");
        let outs = [(); 3].map(|()| add(&mut h, "output.screen"));
        for out in &outs[1..] {
            let c = Command::Connect { from: (a, "output".into()), to: (*out, "input".into()) };
            sync::apply(&mut h, c, None).unwrap();
        }
        // The first output is not fed by the node: skipped, whatever its rank.
        assert_eq!(output_of(h.graph(), a, &outs), Some(outs[1]));
        assert_eq!(output_of(h.graph(), a, &[outs[2], outs[0], outs[1]]), Some(outs[2]));
        assert_eq!(output_of(h.graph(), alone, &outs), None);
    }

    #[test]
    fn shifted_after_sees_every_path_of_a_diamond() {
        let mut h = History::new(Graph::new());
        let a = add(&mut h, "texture.grid_warp");
        let pin = add(&mut h, "texture.corner_pin");
        let mix = add(&mut h, "texture.composite");
        let out = add(&mut h, "output.screen");
        let link = |h: &mut History, from: NodeId, to: NodeId, p: &str| {
            let c = Command::Connect { from: (from, "output".into()), to: (to, p.into()) };
            sync::apply(h, c, None).unwrap();
        };
        // a reaches the composite directly (bottom) and through the corner pin (top).
        link(&mut h, a, pin, "input");
        link(&mut h, a, mix, "bottom");
        link(&mut h, pin, mix, "top");
        link(&mut h, mix, out, "input");
        assert!(shifted_after(h.graph(), out, a));
    }

    #[test]
    fn the_node_to_select_is_the_last_one_that_moves_the_image() {
        let mut h = History::new(Graph::new());
        let [surfaces, grid, pin, out] = ["texture.surfaces", "texture.grid_warp", "texture.corner_pin", "output.screen"].map(|k| add(&mut h, k));
        let before = add(&mut h, "texture.corner_pin");
        for (from, to, port) in [(before, surfaces, "input_1"), (surfaces, grid, "input"), (grid, pin, "input"), (pin, out, "input")] {
            sync::apply(&mut h, Command::Connect { from: (from, "output".into()), to: (to, port.into()) }, None).unwrap();
        }
        let g = h.graph();
        assert!(targets(g, out).contains(&surfaces));
        assert_eq!(shifting_node(g, out, surfaces), Some(pin));
        assert_eq!(shifting_node(g, out, grid), Some(pin));
        assert_eq!(shifting_node(g, out, pin), None);
        // The surfaces move the image of what is before them.
        assert!(shifted_after(g, out, before) && !shifted_after(g, out, pin));
    }

    #[test]
    fn the_controls_leave_the_handles_free() {
        let r = |x: f32, y: f32| Rect::from_min_size(egui::pos2(x, y), vec2(100.0, 30.0));
        let places = [r(10.0, 40.0), r(800.0, 40.0), r(10.0, 500.0)];
        assert_eq!(clear_place(&places, &[egui::pos2(400.0, 300.0)]), 0);
        // On the first place, and just beside the second one.
        assert_eq!(clear_place(&places, &[egui::pos2(50.0, 50.0), egui::pos2(910.0, 60.0)]), 2);
        let everywhere = places.map(|r| r.center());
        assert_eq!(clear_place(&places, &everywhere), 0);
    }
}
