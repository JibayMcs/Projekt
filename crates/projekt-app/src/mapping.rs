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

mod geometry;

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use egui::{Color32, Key, Modifiers, PointerButton, Pos2, Rect, RichText, Stroke, Ui, vec2};
use projekt_graph::{Command, Graph, History, Node, NodeId, ParamValue, registry};

use crate::{sync, theme};
use geometry::{HANDLE_RADIUS, LINE_TOLERANCE, inside, mire_lines, nearest, nearest_segment, pixel_step, project_on_segment, to_normalized, to_screen, toggle};

/// Kinds of node the mode can align.
pub const KINDS: [&str; 4] = ["texture.corner_pin", "texture.grid_warp", "texture.mask_shape", "texture.edge_blend"];

/// Kinds that move the pixels: after the target, they shift the alignment.
const GEOMETRIC: [&str; 11] = [
    "texture.corner_pin",
    "texture.grid_warp",
    "texture.crop",
    "texture.lens_distort",
    "texture.mirror",
    "texture.tile",
    "texture.transform",
    "texture.remap",
    "texture.displace",
    "texture.layout",
    "texture.projection",
];

const QUAD: [&str; 4] = ["top_left", "top_right", "bottom_right", "bottom_left"];
const BLEND: [&str; 4] = ["left", "right", "top", "bottom"];
const MIN_POLYGON: usize = 3;
const MAX_POLYGON: usize = 256;
const ARROWS: [Key; 4] = [Key::ArrowLeft, Key::ArrowRight, Key::ArrowUp, Key::ArrowDown];
/// Longest pause between two arrow presses of one burst (one undo step); a longer one starts a new step.
pub const NUDGE_BURST_GAP: Duration = Duration::from_millis(600);

/// Nodes of mapping upstream of `output`, the nearest to the output first.
pub fn targets(g: &Graph, output: NodeId) -> Vec<NodeId> {
    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    let mut queue = std::collections::VecDeque::from([output]);
    while let Some(n) = queue.pop_front() {
        if !seen.insert(n) {
            continue;
        }
        if n != output && g.node(n).is_some_and(|x| KINDS.contains(&x.kind.as_str())) {
            found.push(n);
        }
        queue.extend(g.effective_inputs(n).into_values());
    }
    found
}

/// Output on which `node` can be aligned: the first of `outputs` that has it among its targets.
pub fn output_of(g: &Graph, node: NodeId, outputs: &[NodeId]) -> Option<NodeId> {
    outputs.iter().copied().find(|o| targets(g, *o).contains(&node))
}

/// Target at the start: the last selected node if it is one of `targets`, else the nearest to the output.
pub fn default_target(targets: &[NodeId], selected: &[NodeId]) -> Option<NodeId> {
    selected.iter().rev().find(|n| targets.contains(n)).copied().or_else(|| targets.first().copied())
}

/// True if a node that moves the pixels sits between `target` and `output`.
pub fn shifted_after(g: &Graph, output: NodeId, target: NodeId) -> bool {
    /// `Some(shifted)` if `target` is reachable from `n`: `shifted` is true if some path crosses a geometric node.
    /// `path` holds the nodes of the current path only (cycle guard), so no branch hides another.
    fn walk(g: &Graph, n: NodeId, target: NodeId, path: &mut BTreeSet<NodeId>) -> Option<bool> {
        if n == target {
            return Some(false);
        }
        if !path.insert(n) {
            return None;
        }
        let own = g.node(n).is_some_and(|x| GEOMETRIC.contains(&x.kind.as_str()));
        let mut result: Option<bool> = None;
        for s in g.effective_inputs(n).into_values() {
            if let Some(later) = walk(g, s, target, path) {
                result = Some(result.unwrap_or(false) || later || own);
            }
        }
        path.remove(&n);
        result
    }
    // The output node itself is not a transform: start from its sources.
    g.effective_inputs(output).into_values().any(|s| walk(g, s, target, &mut BTreeSet::new()) == Some(true))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    Quad,
    Grid { cols: usize },
    Polygon,
    /// Left, right, top, bottom widths: four lines.
    Blend,
}

/// Handles of a target in the normalized frame of the image.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    shape: Shape,
    points: Vec<[f32; 2]>,
}

fn vec2_of(n: &Node, id: &str, default: [f32; 2]) -> [f32; 2] {
    match n.params.get(id) {
        Some(ParamValue::Vec2(v)) => *v,
        _ => default,
    }
}

fn float_of(n: &Node, id: &str, default: f32) -> f32 {
    match n.params.get(id) {
        Some(ParamValue::Float(v)) => *v,
        _ => default,
    }
}

fn int_of(n: &Node, id: &str, default: i32) -> i32 {
    match n.params.get(id) {
        Some(ParamValue::Int(v)) => *v,
        _ => default,
    }
}

/// Default list of a `Points` parameter of a node kind, read from the registry (empty if none).
fn registry_points(kind: &str, id: &str) -> Vec<[f32; 2]> {
    match registry().get(kind).and_then(|k| k.param(id)).map(|p| &p.default) {
        Some(ParamValue::Points(v)) => v.clone(),
        _ => Vec::new(),
    }
}

impl Model {
    pub fn read(n: &Node) -> Option<Self> {
        match n.kind.as_str() {
            "texture.corner_pin" => {
                let defaults = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
                Some(Self { shape: Shape::Quad, points: (0..4).map(|i| vec2_of(n, QUAD[i], defaults[i])).collect() })
            }
            "texture.grid_warp" => {
                let (cols, rows) = (int_of(n, "cols", 3).max(2) as usize, int_of(n, "rows", 3).max(2) as usize);
                let points = match n.params.get("points") {
                    Some(ParamValue::Points(p)) if p.len() == cols * rows => p.clone(),
                    _ => {
                        // The registry default when it fits this grid size, else a regular grid of it.
                        let default = registry_points(&n.kind, "points");
                        if default.len() == cols * rows { default } else { projekt_graph::regular_grid(cols, rows) }
                    }
                };
                Some(Self { shape: Shape::Grid { cols }, points })
            }
            "texture.mask_shape" => {
                let points = match n.params.get("points") {
                    Some(ParamValue::Points(p)) => p.clone(),
                    _ => registry_points(&n.kind, "points"),
                };
                Some(Self { shape: Shape::Polygon, points })
            }
            "texture.edge_blend" => {
                let [l, r, t, b] = BLEND.map(|id| float_of(n, id, 0.0));
                Some(Self { shape: Shape::Blend, points: vec![[l, 0.5], [1.0 - r, 0.5], [0.5, t], [0.5, 1.0 - b]] })
            }
            _ => None,
        }
    }

    /// Pairs of handles joined by a drawn line (and grabbed as a whole).
    pub fn segments(&self) -> Vec<(usize, usize)> {
        let n = self.points.len();
        match self.shape {
            Shape::Quad | Shape::Polygon => (0..n).map(|i| (i, (i + 1) % n)).collect(),
            Shape::Grid { cols } => {
                let mut v = Vec::new();
                for i in 0..n {
                    if (i + 1) % cols != 0 && i + 1 < n {
                        v.push((i, i + 1));
                    }
                    if i + cols < n {
                        v.push((i, i + cols));
                    }
                }
                v
            }
            Shape::Blend => Vec::new(),
        }
    }

    /// Keeps handle `i` in its range (and on its axis for the lines of a blend).
    fn constrain(&self, i: usize, p: [f32; 2]) -> [f32; 2] {
        let c = |v: f32, lo: f32, hi: f32| if v.is_finite() { v.clamp(lo, hi) } else { lo };
        match self.shape {
            Shape::Quad | Shape::Grid { .. } => [c(p[0], -2.0, 3.0), c(p[1], -2.0, 3.0)],
            Shape::Polygon => [c(p[0], -1.0, 2.0), c(p[1], -1.0, 2.0)],
            Shape::Blend => match i {
                0 => [c(p[0], 0.0, 0.5), 0.5],
                1 => [c(p[0], 0.5, 1.0), 0.5],
                2 => [0.5, c(p[1], 0.0, 0.5)],
                _ => [0.5, c(p[1], 0.5, 1.0)],
            },
        }
    }

    /// This model with the handles of `selection` offset by `delta` (from the positions of `self`).
    pub fn moved(&self, selection: &BTreeSet<usize>, delta: [f32; 2]) -> Self {
        let mut m = self.clone();
        for &i in selection {
            if let Some(p) = self.points.get(i) {
                m.points[i] = self.constrain(i, [p[0] + delta[0], p[1] + delta[1]]);
            }
        }
        m
    }

    /// Command writing this model into `n` (only the parameters that differ).
    pub fn command(&self, n: &Node) -> Command {
        let node = n.id;
        let set = |param: &str, value: ParamValue| Command::SetParam { node, param: param.into(), value };
        let old = Self::read(n);
        let changed = |i: usize| old.as_ref().is_none_or(|o| o.points.get(i) != self.points.get(i));
        let cmds = match self.shape {
            Shape::Quad => (0..4).filter(|i| changed(*i)).map(|i| set(QUAD[i], ParamValue::Vec2(self.points[i]))).collect(),
            Shape::Blend => {
                let width = |i: usize| match i {
                    0 => self.points[0][0],
                    1 => 1.0 - self.points[1][0],
                    2 => self.points[2][1],
                    _ => 1.0 - self.points[3][1],
                };
                (0..4).filter(|i| changed(*i)).map(|i| set(BLEND[i], ParamValue::Float(width(i).clamp(0.0, 0.5)))).collect()
            }
            Shape::Grid { .. } | Shape::Polygon => {
                if old.as_ref().is_some_and(|o| o.points == self.points) { vec![] } else { vec![set("points", ParamValue::Points(self.points.clone()))] }
            }
        };
        Command::Batch(cmds)
    }

    /// Screen positions of the handles. A line of a blend is represented by its middle.
    fn screen(&self, image: Rect) -> Vec<Pos2> {
        self.points.iter().map(|p| to_screen(image, *p)).collect()
    }

    /// Ends of the full line of a blend handle, on screen.
    fn blend_line(&self, image: Rect, i: usize) -> [Pos2; 2] {
        let p = self.points[i];
        if i < 2 {
            [to_screen(image, [p[0], 0.0]), to_screen(image, [p[0], 1.0])]
        } else {
            [to_screen(image, [0.0, p[1]]), to_screen(image, [1.0, p[1]])]
        }
    }

    /// Handle under the pointer.
    fn pick(&self, image: Rect, screen: &[Pos2], p: Pos2) -> Option<usize> {
        if self.shape == Shape::Blend {
            return (0..4)
                .map(|i| {
                    let [a, b] = self.blend_line(image, i);
                    (i, project_on_segment(a, b, p).0.distance(p))
                })
                .filter(|(_, d)| *d <= LINE_TOLERANCE)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(i, _)| i);
        }
        nearest(screen, p, HANDLE_RADIUS)
    }
}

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
}

/// What a frame of the mode asks of the application.
#[derive(Default)]
pub struct Outcome {
    pub errors: Vec<String>,
    pub quit: bool,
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
        self.target = default_target(&targets(g, output), selected);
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

    /// Bar of the mode above the viewer image: the target, the test pattern state, the keys and the
    /// warning of a node that shifts the alignment. Wrapped to the width of the viewer.
    pub fn viewer_bar(&self, ui: &mut Ui, g: &Graph) {
        let Some(output) = self.output else { return };
        let name = self.target.and_then(|t| g.node(t)).map(|n| n.name.clone());
        ui.horizontal_wrapped(|ui| {
            match &name {
                Some(n) => ui.label(RichText::new(projekt_i18n::t!("mapping.target", target = n)).strong()),
                None => ui.label(RichText::new(projekt_i18n::t!("mapping.no_target")).color(theme::WARNING)),
            };
            if self.mire {
                theme::state_tag(ui, &projekt_i18n::t!("mapping.banner_mire"), theme::ACCENT, &projekt_i18n::t!("mapping.mire_tooltip"));
            }
            ui.label(RichText::new(projekt_i18n::t!("mapping.keys")).size(theme::TEXT_SMALL).color(theme::TEXT_SOFT));
        });
        if self.target.is_some_and(|t| shifted_after(g, output, t)) {
            ui.add(egui::Label::new(RichText::new(projekt_i18n::t!("mapping.warning_after")).color(theme::WARNING)).wrap());
        }
    }

    pub fn target(&self) -> Option<NodeId> {
        self.target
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
        self.target = t;
        self.selection.clear();
        self.drag = None;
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
        let key = match &mut self.nudge_burst {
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
        };
        sync::apply(h, cmd, Some(&key)).map(|_| ())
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
        let (tab, mire, escape) = if keyboard {
            ui.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::Tab), i.consume_key(Modifiers::NONE, Key::G), i.consume_key(Modifiers::NONE, Key::Escape)))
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
        let name = self.target.and_then(|t| h.graph().node(t)).map(|n| n.name.clone());

        if self.mire {
            let p = ui.painter();
            p.rect_filled(image, 0.0, Color32::BLACK);
            for [a, b] in mire_lines(image) {
                p.line_segment([a, b], Stroke::new(theme::STROKE, Color32::WHITE));
            }
            p.rect_stroke(image, 0.0, Stroke::new(theme::MIRE_OUTLINE, Color32::WHITE), egui::StrokeKind::Inside);
        }
        // On the viewer, the same information is in the bar above the image (`viewer_bar`).
        if self.surface == Surface::Output {
            self.banner(ui, area, h.graph(), name.as_deref());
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
        // A burst of arrows ends at the first other action once no arrow is held, or after a pause.
        let now = Instant::now();
        let (arrows_held, fresh_press, other_action) = ui.input(|i| {
            let held = ARROWS.iter().any(|k| i.key_down(*k));
            let fresh = i.events.iter().any(|e| matches!(e, egui::Event::Key { key, pressed: true, repeat: false, .. } if ARROWS.contains(key)));
            let other = i.pointer.any_pressed()
                || i.events.iter().any(|e| matches!(e, egui::Event::Key { key, pressed: true, .. } if !ARROWS.contains(key)));
            (held, fresh, other)
        });
        self.track_burst(arrows_held, fresh_press, other_action, now);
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
            let dir = ui.input(|i| {
                let k = |key| i.key_pressed(key) as i32 as f32;
                [k(Key::ArrowRight) - k(Key::ArrowLeft), k(Key::ArrowDown) - k(Key::ArrowUp)]
            });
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
            let r = Rect::from_two_pos(start, p);
            ui.painter().rect_filled(r, 0.0, theme::ACCENT.gamma_multiply(0.15));
            ui.painter().rect_stroke(r, 0.0, Stroke::new(theme::STROKE, theme::ACCENT), egui::StrokeKind::Inside);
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

    /// Help of the mode over the output window (the viewer has its bar instead): the target and
    /// the keys, the test pattern state, the warning of a node that shifts the alignment. Wrapped to
    /// the width of the window, in the top left corner.
    fn banner(&self, ui: &Ui, area: Rect, g: &Graph, name: Option<&str>) {
        let text = match name {
            Some(n) => projekt_i18n::t!("mapping.banner", target = n),
            None => projekt_i18n::t!("mapping.banner_none"),
        };
        let mut lines = vec![(text, theme::TEXT)];
        if self.mire {
            lines.push((projekt_i18n::t!("mapping.banner_mire"), theme::ACCENT));
        }
        if self.output.zip(self.target).is_some_and(|(o, t)| shifted_after(g, o, t)) {
            lines.push((projekt_i18n::t!("mapping.warning_after"), theme::WARNING));
        }
        let at = area.min + vec2(theme::SPACE_L, theme::SPACE_L);
        theme::paint_overlay(ui.painter(), at, area.width() - 2.0 * theme::SPACE_L, &lines);
    }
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
}
