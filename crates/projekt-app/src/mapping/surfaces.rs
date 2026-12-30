//! Editing of the surfaces of `texture.surfaces` in the mapping mode: which surface a click
//! chooses, gestures (points, whole surface, rotation, size) and actions (add, copy, remove, order,
//! lock). No drawing here, see [`super::surfaces_view`].
//!
//! The list is read from the graph and written back at each step, a single surface being replaced:
//! what something else changes meanwhile is kept. An unreadable list is never written over.

use std::collections::BTreeSet;

use egui::{Pos2, Rect};
use projekt_graph::surfaces::{self as list, MAX_POLYGON_POINTS, POINT_MAX, POINT_MIN, Shape, Surface};
use projekt_graph::{Graph, History, NodeId, ParamValue};

use super::geometry::{LINE_TOLERANCE, nearest_segment, to_normalized, to_screen};
use super::snap::{Guide, Targets, snap};
use crate::{sync, theme};

/// Reach of the snapping, on screen (points).
pub const SNAP_REACH: f32 = theme::SPACE_M;
/// Travel under which a press and its release are a click, and two clicks are at the same place.
pub const CLICK_SLOP: f32 = theme::SPACE_XS;
/// Step of a rotation while Shift is held.
const ROTATION_STEP: f32 = std::f32::consts::PI / 12.0;
/// Smallest side of the box around a surface being resized (output pixels).
const MIN_SIDE: f32 = 4.0;

/// Surfaces of the node, or why its list cannot be read.
pub fn read(g: &Graph, node: NodeId) -> Result<Vec<Surface>, String> {
    match g.node(node).and_then(|n| n.params.get("surfaces")) {
        Some(ParamValue::Text(t)) => list::parse_surfaces(t),
        _ => Ok(Vec::new()),
    }
}

/// Writes the list, as one undo step (shared by the writes that have the same `key`).
pub fn write(h: &mut History, node: NodeId, surfaces: &[Surface], key: Option<&str>) -> Result<(), String> {
    let value = ParamValue::Text(list::write_surfaces(surfaces));
    sync::apply(h, projekt_graph::Command::SetParam { node, param: "surfaces".into(), value }, key).map(|_| ())
}

/// Changes the list as it is in the graph now, never a copy read earlier in the frame, so that what
/// was written meanwhile is kept. Nothing is written when `change` returns false.
pub fn edit(h: &mut History, node: NodeId, key: Option<&str>, change: impl FnOnce(&mut Vec<Surface>) -> bool) -> Result<(), String> {
    let mut surfaces = read(h.graph(), node)?;
    if change(&mut surfaces) { write(h, node, &surfaces, key) } else { Ok(()) }
}

/// [`edit`] on the surface `id` alone. Nothing is written if it is gone or left as it was.
pub fn edit_surface(h: &mut History, node: NodeId, id: u32, key: Option<&str>, change: impl FnOnce(&mut Surface)) -> Result<(), String> {
    edit(h, node, key, |surfaces| {
        let Some(i) = list::find_surface(surfaces, id) else { return false };
        let before = surfaces[i].clone();
        change(&mut surfaces[i]);
        surfaces[i] != before
    })
}

/// The surface chosen by default: the top one that is shown.
pub fn top(surfaces: &[Surface]) -> Option<u32> {
    surfaces.iter().rev().find(|s| s.visible).or(surfaces.last()).map(|s| s.id)
}

/// Pairs of points joined by a line, and dragged together by it.
pub fn segments(s: &Surface) -> Vec<(usize, usize)> {
    let n = s.points.len();
    if s.shape != Shape::Grid {
        return (0..n).map(|i| (i, (i + 1) % n)).collect();
    }
    let right = (0..n).filter(|i| (i + 1) % s.cols != 0).map(|i| (i, i + 1));
    let below = (0..n.saturating_sub(s.cols)).map(|i| (i, i + s.cols));
    right.chain(below).collect()
}

/// Outline of the surface, closed: what is shown of a surface that is not being edited.
pub fn outline(s: &Surface) -> Vec<[f32; 2]> {
    match s.shape {
        Shape::Grid => {
            let (c, r) = (s.cols, s.rows);
            let top = 0..c;
            let right = (1..r).map(|j| j * c + c - 1);
            let bottom = (0..c - 1).rev().map(|i| (r - 1) * c + i);
            let left = (1..r - 1).rev().map(|j| j * c);
            top.chain(right).chain(bottom).chain(left).filter_map(|i| s.points.get(i).copied()).collect()
        }
        Shape::Ellipse => match s.output_homography() {
            Some(h) => (0..64)
                .map(|k| {
                    let (sin, cos) = (f64::from(k) / 64.0 * std::f64::consts::TAU).sin_cos();
                    list::apply(&h, [0.5 + 0.5 * cos, 0.5 + 0.5 * sin]).map(|v| v as f32)
                })
                .collect(),
            // Flat or folded: its frame, so that it can still be found and repaired.
            None => s.points.clone(),
        },
        _ => s.points.clone(),
    }
}

/// Identifiers of the surfaces under the pointer, from top to bottom: those that contain it and
/// those whose outline it touches. The hidden ones come last, whatever their order.
pub fn stack_at(surfaces: &[Surface], image: Rect, p: Pos2) -> Vec<u32> {
    let at = to_normalized(image, p);
    let on_line = |s: &Surface| {
        let line: Vec<Pos2> = outline(s).into_iter().map(|q| to_screen(image, q)).collect();
        let ring: Vec<_> = (0..line.len()).map(|i| (i, (i + 1) % line.len())).collect();
        nearest_segment(&line, &ring, p, LINE_TOLERANCE).is_some()
    };
    let hit: Vec<&Surface> = surfaces.iter().rev().filter(|s| s.contains(at) || on_line(s)).collect();
    let (shown, hidden): (Vec<_>, Vec<_>) = hit.into_iter().partition(|s| s.visible);
    shown.into_iter().chain(hidden).map(|s| s.id).collect()
}

/// Surface chosen by a click on `stack` (from top to bottom): the top one, or, when the click
/// repeats the previous one at the same place, the one just below the active surface, then the top again.
pub fn choose(stack: &[u32], active: Option<u32>, repeated: bool) -> Option<u32> {
    match active.and_then(|a| stack.iter().position(|s| *s == a)) {
        Some(i) if repeated => Some(stack[(i + 1) % stack.len()]),
        _ => stack.first().copied(),
    }
}

/// Name not used yet: `name` itself, else `name` with the next free number. Two surfaces of the
/// same name would follow the same channel; without a name, a surface goes by its number.
pub fn free_name(surfaces: &[Surface], name: &str) -> String {
    let used = |n: &str| surfaces.iter().any(|s| s.name == n);
    if name.is_empty() || !used(name) {
        return name.to_string();
    }
    // Only a number of its own is counted on: "3-2" is a place, not the second of "3-".
    let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let stem = if stem.is_empty() || stem.ends_with(char::is_whitespace) { stem.trim_end() } else { name };
    let separator = if stem.is_empty() { "" } else { " " };
    (2..).map(|k| format!("{stem}{separator}{k}")).find(|n| !used(n)).expect("a bounded list leaves free names")
}

/// What a gesture changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Grip {
    /// The selected points.
    Points,
    /// The whole surface.
    Body,
    Rotate,
    Scale,
}

/// A press in progress on the active surface.
#[derive(Debug, Clone)]
pub struct Gesture {
    pub node: NodeId,
    id: u32,
    pub grip: Grip,
    /// Points at the press, so that the offsets never accumulate.
    base: Vec<[f32; 2]>,
    /// Pointer at the press, on screen.
    pub start: Pos2,
    key: String,
    /// The pointer left the place of the press: a drag, no longer a click.
    pub dragged: bool,
    /// This press chose the surface: its release does not choose another one.
    pub chose: bool,
}

/// What a drag needs to know of the screen and the keyboard.
#[derive(Debug, Clone, Copy)]
pub struct View {
    /// Rectangle the image covers.
    pub image: Rect,
    /// Pixels of the output.
    pub size: (u32, u32),
    /// Snapping (on in the bar, and not suspended by its key).
    pub snap: bool,
    /// Rotation by steps.
    pub steps: bool,
}

/// Action of the keyboard, the menu or the bar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    /// Adds a surface, centred on the point if there is one.
    Add(Shape, Option<[f32; 2]>),
    Duplicate,
    Remove,
    /// To the top, one step up, one step down, to the bottom.
    ToTop,
    Up,
    Down,
    ToBottom,
    ToggleLock,
    /// Adds a corner to a polygon, on a segment, at a position along it.
    InsertPoint(usize, f32),
    RemovePoints,
}

/// State of the editing (of one node at a time).
#[derive(Default)]
pub struct Editor {
    /// The user switched the snapping off (kept from one use of the mode to the next).
    pub snap_off: bool,
    /// Identifier of the active surface.
    pub active: Option<u32>,
    /// A first surface was made active (once per entry in the mode: a click beside deselects).
    pub started: bool,
    /// Selected points of the active surface; none: the whole surface.
    pub points: BTreeSet<usize>,
    pub gesture: Option<Gesture>,
    /// What the drag is snapped to.
    pub guides: Vec<Guide>,
    /// Place of the last click, until something else happens.
    pub last_click: Option<Pos2>,
    /// Where the context menu was opened.
    pub menu_at: Pos2,
}

impl Editor {
    /// Forgets the surface being edited, not the preferences.
    pub fn reset(&mut self) {
        *self = Self { snap_off: self.snap_off, ..Self::default() };
    }

    /// Makes `id` the active surface, as a whole.
    pub fn activate(&mut self, id: Option<u32>) {
        self.active = id;
        self.points.clear();
        self.gesture = None;
        self.guides.clear();
    }

    /// Makes `id` the active surface, chosen before: on entry, the top one is not taken instead.
    pub fn restore(&mut self, id: Option<u32>) {
        self.started = true;
        self.activate(id);
    }

    /// Drops what no longer exists (undo, removal elsewhere). On entry, the top surface is active.
    pub fn follow(&mut self, surfaces: &[Surface]) {
        if !self.started {
            self.started = true;
            self.activate(top(surfaces));
        }
        match self.active_in(surfaces) {
            Some(i) => self.points.retain(|p| *p < surfaces[i].points.len()),
            None if self.active.is_some() => self.activate(None),
            None => {}
        }
    }

    pub fn active_in(&self, surfaces: &[Surface]) -> Option<usize> {
        self.active.and_then(|id| list::find_surface(surfaces, id))
    }

    /// Corners of a polygon are selected: Delete is about them, not about the surface.
    pub fn takes_corners(&self, surfaces: &[Surface]) -> bool {
        !self.points.is_empty() && self.active_in(surfaces).is_some_and(|i| surfaces[i].shape == Shape::Polygon)
    }

    /// Starts a gesture on the active surface. `key`: history key of its writes.
    pub fn press(&mut self, node: NodeId, surfaces: &[Surface], grip: Grip, start: Pos2, key: String, chose: bool) {
        let Some(s) = self.active_in(surfaces).map(|i| &surfaces[i]) else { return };
        self.gesture = Some(Gesture { node, id: s.id, grip, base: s.points.clone(), start, key, dragged: false, chose });
    }

    /// Follows the pointer: one undo step for the whole gesture. A locked surface never moves.
    pub fn drag_to(&mut self, h: &mut History, pointer: Pos2, view: View) -> Result<(), String> {
        let Some(g) = &mut self.gesture else { return Ok(()) };
        g.dragged |= pointer.distance(g.start) > CLICK_SLOP;
        if !g.dragged {
            return Ok(());
        }
        self.last_click = None;
        self.guides.clear();
        let g = g.clone();
        let mut surfaces = read(h.graph(), g.node)?;
        let Some(at) = list::find_surface(&surfaces, g.id).filter(|i| surfaces[*i].points.len() == g.base.len()) else {
            self.gesture = None;
            return Ok(());
        };
        if surfaces[at].locked {
            return Ok(());
        }
        let moved = match g.grip {
            Grip::Points | Grip::Body => Some(self.shift(&g, &surfaces, pointer, view)),
            Grip::Rotate => rotated(&g.base, view.image, g.start, pointer, view.steps),
            Grip::Scale => scaled(&g.base, view.image, view.size, g.start, pointer),
        };
        match moved {
            Some(points) if points != surfaces[at].points => {
                surfaces[at].points = points;
                write(h, g.node, &surfaces, Some(&g.key))
            }
            _ => Ok(()),
        }
    }

    /// Points of the gesture moved with the pointer, snapped if they can.
    fn shift(&mut self, g: &Gesture, surfaces: &[Surface], pointer: Pos2, view: View) -> Vec<[f32; 2]> {
        let moving: Vec<usize> = if g.grip == Grip::Body { (0..g.base.len()).collect() } else { self.points.iter().copied().filter(|i| *i < g.base.len()).collect() };
        let (from, to) = (to_normalized(view.image, g.start), to_normalized(view.image, pointer));
        let free = offset(&g.base, &moving, [to[0] - from[0], to[1] - from[1]]);
        let mut points = free.clone();
        if view.snap {
            let whole = moving.len() == g.base.len();
            let centre = whole.then(|| {
                let [x0, y0, x1, y1] = bounds(&free);
                [(x0 + x1) / 2.0, (y0 + y1) / 2.0]
            });
            let mut dragged: Vec<_> = moving.iter().map(|i| free[*i]).collect();
            let guides = snap(&mut dragged, centre, &targets(surfaces, g.id), view.image.size().into(), SNAP_REACH);
            // Past the allowed range, the free position is kept.
            if dragged.iter().all(in_range) {
                for (i, p) in moving.iter().zip(dragged) {
                    points[*i] = p;
                }
                self.guides = guides;
            }
        }
        points
    }

    /// The list with the selected points of the active surface, or all of it, moved by `delta`;
    /// `None` when nothing moves (no active surface, locked, at the limit).
    pub fn nudged(&self, surfaces: &[Surface], delta: [f32; 2]) -> Option<Vec<Surface>> {
        let i = self.active_in(surfaces).filter(|i| !surfaces[*i].locked)?;
        let all = &surfaces[i].points;
        let moving: Vec<usize> = if self.points.is_empty() { (0..all.len()).collect() } else { self.points.iter().copied().filter(|p| *p < all.len()).collect() };
        let points = offset(all, &moving, delta);
        (points != *all).then(|| {
            let mut v = surfaces.to_vec();
            v[i].points = points;
            v
        })
    }

    /// Runs an action on the active surface: one undo step. What a lock forbids does nothing.
    pub fn run(&mut self, h: &mut History, node: NodeId, action: Action) -> Result<(), String> {
        let mut surfaces = read(h.graph(), node)?;
        let too_many = || projekt_i18n::t!("engine.texture.surfaces.too_many", max = list::MAX_SURFACES);
        self.gesture = None;
        self.last_click = None;
        if let Action::Add(shape, at) = action {
            let name = free_name(&surfaces, &projekt_i18n::t!("mapping.surfaces.new_name"));
            let i = list::add_surface(&mut surfaces, shape, &name).ok_or_else(too_many)?;
            if let Some(p) = at {
                list::move_surface(&mut surfaces, i, [p[0] - 0.5, p[1] - 0.5]);
            }
            self.activate(Some(surfaces[i].id));
            return write(h, node, &surfaces, None);
        }
        let Some(i) = self.active_in(&surfaces) else { return Ok(()) };
        let last = surfaces.len() - 1;
        let order = |surfaces: &mut Vec<Surface>, to: usize| to != i && list::reorder_surface(surfaces, i, to);
        let locked = surfaces[i].locked;
        let changed = match action {
            Action::Add(..) => false,
            Action::Duplicate => {
                let name = free_name(&surfaces, &surfaces[i].name.clone());
                let copy = list::duplicate_surface(&mut surfaces, i, &name).ok_or_else(too_many)?;
                self.activate(Some(surfaces[copy].id));
                true
            }
            Action::Remove if !locked => {
                list::remove_surface(&mut surfaces, i);
                self.activate(None);
                true
            }
            Action::ToTop => order(&mut surfaces, last),
            Action::Up => order(&mut surfaces, (i + 1).min(last)),
            Action::Down => order(&mut surfaces, i.saturating_sub(1)),
            Action::ToBottom => order(&mut surfaces, 0),
            Action::ToggleLock => {
                surfaces[i].locked = !locked;
                true
            }
            Action::InsertPoint(segment, t) if !locked => {
                let s = &mut surfaces[i];
                match segments(s).get(segment) {
                    Some(&(a, b)) if s.shape == Shape::Polygon && s.points.len() < MAX_POLYGON_POINTS => {
                        let (pa, pb) = (s.points[a], s.points[b]);
                        s.points.insert(a + 1, [pa[0] + (pb[0] - pa[0]) * t, pa[1] + (pb[1] - pa[1]) * t]);
                        self.points = BTreeSet::from([a + 1]);
                        true
                    }
                    _ => false,
                }
            }
            Action::RemovePoints if !locked && self.can_remove_points(&surfaces[i]) => {
                let doomed = std::mem::take(&mut self.points);
                let mut at = 0..;
                surfaces[i].points.retain(|_| !doomed.contains(&at.next().unwrap_or(usize::MAX)));
                true
            }
            Action::Remove | Action::InsertPoint(..) | Action::RemovePoints => false,
        };
        if changed { write(h, node, &surfaces, None) } else { Ok(()) }
    }

    /// The selected points can go: those of a polygon that keeps three corners.
    pub fn can_remove_points(&self, s: &Surface) -> bool {
        s.shape == Shape::Polygon && !self.points.is_empty() && s.points.len() >= self.points.len() + 3
    }
}

/// What the other surfaces that are shown offer to a dragged one.
fn targets(surfaces: &[Surface], dragged: u32) -> Targets {
    let mut t = Targets::default();
    for s in surfaces.iter().filter(|s| s.visible && s.id != dragged) {
        t.points.extend(&s.points);
        t.edges.extend(segments(s).into_iter().map(|(a, b)| [s.points[a], s.points[b]]));
    }
    t
}

/// Smallest box around the points: `[left, top, right, bottom]`.
pub fn bounds(points: &[[f32; 2]]) -> [f32; 4] {
    points.iter().fold([f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])])
}

fn in_range(p: &[f32; 2]) -> bool {
    p.iter().all(|v| (POINT_MIN..=POINT_MAX).contains(v))
}

/// Shifts the points `moving` by `delta`, reduced so that all of them stay in range together.
fn offset(points: &[[f32; 2]], moving: &[usize], delta: [f32; 2]) -> Vec<[f32; 2]> {
    let mut out = points.to_vec();
    if moving.is_empty() || !delta.iter().all(|d| d.is_finite()) {
        return out;
    }
    let taken: Vec<_> = moving.iter().map(|i| points[*i]).collect();
    let [x0, y0, x1, y1] = bounds(&taken);
    let fit = |d: f32, low: f32, high: f32| d.min(POINT_MAX - high).max(POINT_MIN - low);
    let d = [fit(delta[0], x0, x1), fit(delta[1], y0, y1)];
    for &i in moving {
        out[i] = [(out[i][0] + d[0]).clamp(POINT_MIN, POINT_MAX), (out[i][1] + d[1]).clamp(POINT_MIN, POINT_MAX)];
    }
    out
}

/// Centre of the box around the points, on screen: what a rotation and a change of size leave in place.
fn pivot(points: &[[f32; 2]], image: Rect) -> Pos2 {
    let [x0, y0, x1, y1] = bounds(points);
    to_screen(image, [(x0 + x1) / 2.0, (y0 + y1) / 2.0])
}

/// The points turned around their centre, as the pointer turned since the press. The turn is made on
/// screen, where the pixels are square: the shape is kept. `None` if a point would leave the range.
fn rotated(points: &[[f32; 2]], image: Rect, start: Pos2, pointer: Pos2, steps: bool) -> Option<Vec<[f32; 2]>> {
    let c = pivot(points, image);
    let (from, to) = (start - c, pointer - c);
    if from.length() < 1.0 || to.length() < 1.0 {
        return None;
    }
    let mut angle = to.angle() - from.angle();
    if steps {
        angle = (angle / ROTATION_STEP).round() * ROTATION_STEP;
    }
    let turn = egui::emath::Rot2::from_angle(angle);
    let out: Vec<_> = points.iter().map(|p| to_normalized(image, c + turn * (to_screen(image, *p) - c))).collect();
    out.iter().all(in_range).then_some(out)
}

/// The points moved away from their centre, or closer, as the pointer did since the press.
/// `None` if a point would leave the range.
fn scaled(points: &[[f32; 2]], image: Rect, size: (u32, u32), start: Pos2, pointer: Pos2) -> Option<Vec<[f32; 2]>> {
    let c = pivot(points, image);
    let from = start.distance(c);
    if from < 1.0 {
        return None;
    }
    let [x0, y0, x1, y1] = bounds(points);
    let sides = [(x1 - x0) * size.0 as f32, (y1 - y0) * size.1 as f32];
    // The largest side stays visible; an already tiny surface can only grow.
    let least = (MIN_SIDE / sides[0].max(sides[1]).max(f32::EPSILON)).min(1.0);
    let k = (pointer.distance(c) / from).max(least);
    let c = to_normalized(image, c);
    let out: Vec<_> = points.iter().map(|p| [c[0] + (p[0] - c[0]) * k, c[1] + (p[1] - c[1]) * k]).collect();
    out.iter().all(in_range).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};
    use projekt_graph::{Command, Graph};

    /// Image of 800 x 400 screen points, for an output of 1600 x 800 pixels.
    fn view(snap: bool) -> View {
        View { image: Rect::from_min_size(pos2(100.0, 50.0), vec2(800.0, 400.0)), size: (1600, 800), snap, steps: false }
    }

    fn square(id: u32, x: f32, y: f32, side: f32) -> Surface {
        Surface { id, points: vec![[x, y], [x + side, y], [x + side, y + side], [x, y + side]], ..Default::default() }
    }

    fn setup(surfaces: &[Surface]) -> (History, NodeId, Editor) {
        let mut h = History::new(Graph::new());
        let n = sync::apply(&mut h, Command::AddNode { kind: "texture.surfaces".into(), position: [0.0, 0.0], name: None }, None).unwrap().unwrap();
        write(&mut h, n, surfaces, None).unwrap();
        (h, n, Editor::default())
    }

    fn drag(e: &mut Editor, h: &mut History, n: NodeId, id: u32, grip: Grip, by: egui::Vec2, view: View) {
        let list = read(h.graph(), n).unwrap();
        e.active = Some(id);
        let start = pos2(300.0, 200.0);
        e.press(n, &list, grip, start, format!("test:{by:?}"), false);
        for k in 1..=4 {
            e.drag_to(h, start + by * (k as f32 / 4.0), view).unwrap();
        }
        e.gesture = None;
    }

    #[test]
    fn a_click_takes_the_top_surface_and_a_repeated_one_goes_down() {
        let stack = [7, 4, 2];
        assert_eq!(choose(&stack, None, false), Some(7));
        assert_eq!(choose(&stack, Some(4), false), Some(7));
        assert_eq!(choose(&stack, Some(7), true), Some(4));
        assert_eq!(choose(&stack, Some(4), true), Some(2));
        // Past the bottom, the top again.
        assert_eq!(choose(&stack, Some(2), true), Some(7));
        assert_eq!(choose(&stack, Some(9), true), Some(7));
        assert_eq!(choose(&[], Some(9), true), None);
    }

    #[test]
    fn the_stack_goes_from_top_to_bottom_with_the_hidden_ones_last() {
        let mut v = vec![square(1, 0.1, 0.1, 0.5), square(2, 0.2, 0.2, 0.5), square(3, 0.3, 0.3, 0.1), square(4, 0.8, 0.1, 0.1)];
        let image = view(true).image;
        let at = to_screen(image, [0.35, 0.35]);
        assert_eq!(stack_at(&v, image, at), vec![3, 2, 1]);
        v[2].visible = false;
        v[1].locked = true;
        assert_eq!(stack_at(&v, image, at), vec![2, 1, 3]);
        // Just outside the outline: still taken by its line.
        assert_eq!(stack_at(&v, image, to_screen(image, [0.8, 0.15]) - vec2(3.0, 0.0)), vec![4]);
        assert!(stack_at(&v, image, to_screen(image, [0.95, 0.95])).is_empty());
    }

    #[test]
    fn a_corner_dragged_near_another_takes_its_exact_place() {
        let (mut h, n, mut e) = setup(&[square(1, 0.123, 0.217, 0.2), square(2, 0.6, 0.3, 0.2)]);
        let target = read(h.graph(), n).unwrap()[0].points[1];
        let start = read(h.graph(), n).unwrap()[1].points[0];
        // Stops 5 screen points short of the corner, on each axis.
        let by = to_screen(view(true).image, target) - to_screen(view(true).image, start) + vec2(5.0, 5.0);
        e.points = BTreeSet::from([0]);
        drag(&mut e, &mut h, n, 2, Grip::Points, by, view(true));
        assert_eq!(read(h.graph(), n).unwrap()[1].points[0], target);
        h.undo().unwrap();
        // The same gesture with the snapping suspended stays where the pointer is.
        drag(&mut e, &mut h, n, 2, Grip::Points, by, view(false));
        let free = read(h.graph(), n).unwrap()[1].points[0];
        assert!((free[0] - target[0] - 5.0 / 800.0).abs() < 1e-5 && (free[1] - target[1] - 5.0 / 400.0).abs() < 1e-5, "{free:?}");
        assert!(e.guides.is_empty());
    }

    #[test]
    fn a_whole_surface_snaps_by_both_corners_of_its_edge() {
        let (mut h, n, mut e) = setup(&[square(1, 0.123, 0.217, 0.3), square(2, 0.6, 0.3, 0.3)]);
        let image = view(true).image;
        let list = read(h.graph(), n).unwrap();
        let by = to_screen(image, list[0].points[1]) - to_screen(image, list[1].points[0]) + vec2(4.0, -3.0);
        drag(&mut e, &mut h, n, 2, Grip::Body, by, view(true));
        let list = read(h.graph(), n).unwrap();
        assert_eq!(list[1].points[0], list[0].points[1]);
        assert_eq!(list[1].points[3], list[0].points[2]);
    }

    #[test]
    fn every_gesture_is_one_undo_step() {
        let before = [square(1, 0.3, 0.3, 0.2)];
        for grip in [Grip::Points, Grip::Body, Grip::Rotate, Grip::Scale] {
            let (mut h, n, mut e) = setup(&before);
            e.points = BTreeSet::from([1, 2]);
            drag(&mut e, &mut h, n, 1, grip, vec2(60.0, 90.0), view(true));
            assert_ne!(read(h.graph(), n).unwrap(), before, "{grip:?}");
            h.undo().unwrap();
            assert_eq!(read(h.graph(), n).unwrap(), before, "{grip:?}");
        }
    }

    #[test]
    fn a_locked_surface_never_moves() {
        let mut locked = square(1, 0.3, 0.3, 0.2);
        locked.locked = true;
        let (mut h, n, mut e) = setup(&[locked]);
        let revision = h.graph().revision();
        for grip in [Grip::Points, Grip::Body, Grip::Rotate, Grip::Scale] {
            e.points = BTreeSet::from([0]);
            drag(&mut e, &mut h, n, 1, grip, vec2(60.0, 90.0), view(true));
        }
        assert!(e.nudged(&read(h.graph(), n).unwrap(), [0.1, 0.1]).is_none());
        e.run(&mut h, n, Action::Remove).unwrap();
        e.run(&mut h, n, Action::RemovePoints).unwrap();
        e.run(&mut h, n, Action::InsertPoint(0, 0.5)).unwrap();
        assert_eq!(h.graph().revision(), revision);
        // Unlocked, it moves again.
        e.run(&mut h, n, Action::ToggleLock).unwrap();
        assert!(e.nudged(&read(h.graph(), n).unwrap(), [0.1, 0.1]).is_some());
    }

    #[test]
    fn a_turn_keeps_the_shape_on_screen_and_a_resize_its_centre() {
        let v = view(true);
        let base = square(1, 0.4, 0.4, 0.2).points;
        let c = pivot(&base, v.image);
        // A quarter turn, on an image twice as wide as high.
        let turned = rotated(&base, v.image, c + vec2(0.0, -50.0), c + vec2(80.0, 0.0), false).unwrap();
        let side = |p: &[[f32; 2]], a: usize, b: usize| to_screen(v.image, p[a]).distance(to_screen(v.image, p[b]));
        assert!((side(&turned, 0, 1) - side(&base, 0, 1)).abs() < 1e-2 && (side(&turned, 1, 2) - side(&base, 1, 2)).abs() < 1e-2);
        assert!((to_screen(v.image, turned[0]) - c - vec2(40.0, -80.0)).length() < 1e-2, "{turned:?}");
        // With steps, 20 degrees become 15.
        let at = c + egui::Vec2::angled(20f32.to_radians()) * 50.0;
        let stepped = rotated(&base, v.image, c + vec2(50.0, 0.0), at, true).unwrap();
        let expected = egui::emath::Rot2::from_angle(ROTATION_STEP) * (to_screen(v.image, base[0]) - c);
        assert!((to_screen(v.image, stepped[0]) - c - expected).length() < 1e-2);
        let double = scaled(&base, v.image, v.size, c + vec2(30.0, 0.0), c + vec2(60.0, 0.0)).unwrap();
        assert!((double[0][0] - 0.3).abs() < 1e-5 && (double[2][1] - 0.7).abs() < 1e-5);
        // Down to nothing: it can still be seen. Out of range: refused.
        let tiny = bounds(&scaled(&base, v.image, v.size, c + vec2(30.0, 0.0), c).unwrap());
        assert!((tiny[2] - tiny[0]) * 1600.0 >= MIN_SIDE - 0.01);
        assert!(scaled(&base, v.image, v.size, c + vec2(1.0, 0.0), c + vec2(90.0, 0.0)).is_none());
    }

    #[test]
    fn surfaces_are_added_copied_ordered_and_removed_one_step_each() {
        let (mut h, n, mut e) = setup(&[]);
        let ids = |h: &History| read(h.graph(), n).unwrap().iter().map(|s| s.id).collect::<Vec<_>>();
        e.run(&mut h, n, Action::Add(Shape::Quad, None)).unwrap();
        e.run(&mut h, n, Action::Add(Shape::Polygon, Some([0.4, 0.6]))).unwrap();
        e.run(&mut h, n, Action::Duplicate).unwrap();
        assert_eq!(ids(&h), [1, 2, 3]);
        assert_eq!(e.active, Some(3));
        let names: Vec<String> = read(h.graph(), n).unwrap().into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["Surface 1", "Surface 2", "Surface 3"]);
        e.run(&mut h, n, Action::ToBottom).unwrap();
        assert_eq!(ids(&h), [3, 1, 2]);
        e.run(&mut h, n, Action::Up).unwrap();
        assert_eq!(ids(&h), [1, 3, 2]);
        h.undo().unwrap();
        assert_eq!(ids(&h), [3, 1, 2]);
        // Already at the bottom: nothing is written.
        let revision = h.graph().revision();
        e.run(&mut h, n, Action::Down).unwrap();
        assert_eq!(h.graph().revision(), revision);
        e.run(&mut h, n, Action::Remove).unwrap();
        assert_eq!((ids(&h), e.active), (vec![1, 2], None));
    }

    #[test]
    fn a_copy_counts_on_a_number_of_its_own() {
        let named = |n: &str| Surface { name: n.into(), ..Default::default() };
        let v = [named("Surface 1"), named("Window 3-2")];
        assert_eq!(free_name(&v, "Surface 1"), "Surface 2");
        assert_eq!(free_name(&v, "Window 3-2"), "Window 3-2 2");
    }

    #[test]
    fn corners_of_a_polygon_are_added_and_removed_down_to_three() {
        let (mut h, n, mut e) = setup(&[]);
        let count = |h: &History| read(h.graph(), n).unwrap()[0].points.len();
        e.run(&mut h, n, Action::Add(Shape::Polygon, None)).unwrap();
        e.run(&mut h, n, Action::InsertPoint(5, 0.5)).unwrap();
        assert_eq!((count(&h), e.points.clone()), (7, BTreeSet::from([6])));
        e.points = BTreeSet::from([0, 2, 4, 6]);
        e.run(&mut h, n, Action::RemovePoints).unwrap();
        assert_eq!(count(&h), 3);
        e.points = BTreeSet::from([0]);
        e.run(&mut h, n, Action::RemovePoints).unwrap();
        assert_eq!(count(&h), 3);
    }

    #[test]
    fn an_unreadable_list_is_never_written_over() {
        let (mut h, n, mut e) = setup(&[]);
        let damaged = ParamValue::Text("[{\"id\": 1,".into());
        sync::apply(&mut h, Command::SetParam { node: n, param: "surfaces".into(), value: damaged.clone() }, None).unwrap();
        assert!(e.run(&mut h, n, Action::Add(Shape::Quad, None)).is_err());
        assert_eq!(h.graph().node(n).unwrap().params["surfaces"], damaged);
    }

    #[test]
    fn the_outline_of_a_grid_goes_around_it() {
        let grid = Surface { shape: Shape::Grid, points: projekt_graph::regular_grid(3, 3), ..Default::default() };
        assert_eq!(outline(&grid), [[0.0, 0.0], [0.5, 0.0], [1.0, 0.0], [1.0, 0.5], [1.0, 1.0], [0.5, 1.0], [0.0, 1.0], [0.0, 0.5]]);
        assert_eq!(segments(&grid).len(), 12);
    }
}
