//! The mapping mode on `channels.projector_align`: a numbered cross for each point of the model,
//! to put on its real place, with the lines of the model over the image to judge the result. The
//! points, their vertices and the projector found are in [`crate::framing::projector_align`].

use std::collections::BTreeSet;
use std::time::Instant;

use egui::{Align2, Color32, CursorIcon, FontId, Key, Modifiers, Painter, PointerButton, Popup, Pos2, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2};
use projekt_graph::projector_solve::AlignPoint;
use projekt_graph::{Graph, History, NodeId};
use projekt_i18n::t;

use super::geometry::{HANDLE_RADIUS, inside, nearest, pixel_step, to_normalized, toggle};
use super::{Mapping, Outcome};
use crate::framing::projector_align::scene::Lens;
use crate::framing::projector_align::shared::Shared;
use crate::framing::projector_align::status::Status;
use crate::framing::projector_align::{paint_wire, point_color, point_state, points, wire_button};
use crate::theme;

/// Length of an arm of a cross: this part of the height of the image, within the limits below.
const ARM_PART: f32 = 1.0 / 36.0;
const ARM_MIN: f32 = theme::SPACE_L;
const ARM_MAX: f32 = 2.0 * theme::SPACE_2XL;
/// Around the exact place, nothing is drawn: the real point stays visible.
const HOLE: f32 = theme::SPACE_2XS;

/// Crosses being dragged: where they were at the press, so that the offset never accumulates.
#[derive(Debug, Clone)]
pub(super) struct Drag {
    node: NodeId,
    key: String,
    start: [f32; 2],
    /// Number, vertex and place of each cross moved.
    base: Vec<(usize, [f64; 3], [f64; 2])>,
}

/// Moves crosses to `places`, in the list as it is in the graph now.
fn put(h: &mut History, node: NodeId, key: &str, places: &[(usize, [f64; 3], [f64; 2])]) -> Result<bool, String> {
    points::edit(h, node, Some(key), |list| {
        for (i, model, place) in places {
            if let Some(p) = list.get_mut(*i).filter(|p| p.model == *model) {
                p.place = Some(place.map(|v| v.clamp(0.0, 1.0)));
            }
        }
    })
}

/// The point the next click on an empty place puts: the selected one, else the first to place.
fn next_to_place(list: &[AlignPoint], selected: &BTreeSet<usize>) -> Option<usize> {
    let waiting = |i: &usize| list.get(*i).is_some_and(|p| p.place.is_none() && !p.off);
    selected.iter().copied().find(waiting).or_else(|| (0..list.len()).find(waiting))
}

fn on_screen(image: Rect, q: [f64; 2]) -> Pos2 {
    pos2(image.min.x + (q[0] * f64::from(image.width())) as f32, image.min.y + (q[1] * f64::from(image.height())) as f32)
}

/// The crosses shown: number in the list and position.
fn crosses(list: &[AlignPoint], image: Rect) -> (Vec<usize>, Vec<Pos2>) {
    list.iter().enumerate().filter_map(|(i, p)| Some((i, on_screen(image, p.place?)))).unzip()
}

impl Mapping {
    /// The target, when it is an aligned projector.
    pub(super) fn crosses_target(&self, g: &Graph) -> Option<NodeId> {
        self.target.filter(|t| g.node(*t).is_some_and(|n| n.kind == points::KIND))
    }

    /// Places of the crosses, that the controls must leave free.
    pub(super) fn cross_handles(&self, g: &Graph, node: NodeId, image: Rect) -> Vec<Pos2> {
        points::read(g, node).map(|list| crosses(&list, image).1).unwrap_or_default()
    }

    /// What the bar of the mode says of the alignment: its state, and what a click will do.
    pub(super) fn cross_lines(&self, ctx: &egui::Context, g: &Graph, node: NodeId) -> Vec<(String, Color32)> {
        let list = match points::read(g, node) {
            Ok(list) => list,
            Err(e) => return vec![(e, theme::ERROR_TEXT)],
        };
        let shared = Shared::of(ctx);
        let mut state = shared.lock();
        let mut lines = state.status(g, node, &list).lines();
        let selected = state.selected(node, list.len());
        if list.is_empty() {
            lines.push((t!("projector_align.no_point"), theme::ACCENT));
        } else if let Some(i) = next_to_place(&list, &selected) {
            lines.push((t!("projector_align.place_next", point = i + 1), theme::ACCENT));
        }
        lines
    }

    /// Controls of the crosses in the bar of the mode.
    pub(super) fn cross_controls(&self, ui: &mut Ui) {
        let shared = Shared::of(ui.ctx());
        wire_button(ui, &shared);
    }

    /// One frame of the mode on the points of `node`, the image and the banner being drawn.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn show_crosses(&mut self, ui: &mut Ui, area: Rect, image: Rect, size: (u32, u32), h: &mut History, node: NodeId, keyboard: bool, out: &mut Outcome) {
        let ctx = ui.ctx().clone();
        let shared = Shared::of(&ctx);
        shared.lock().crosses_drawn(node, Instant::now());
        // An unreadable list: said by the bar, and nothing can be edited.
        let Ok(mut list) = points::read(h.graph(), node) else {
            self.crosses = None;
            return;
        };
        let mut selected = shared.lock().selected(node, list.len());
        if self.crosses.as_ref().is_some_and(|d| d.node != node) {
            self.crosses = None;
        }

        let response = ui.interact(area, egui::Id::unique("mapping-crosses"), Sense::click());
        // A click that closes a menu does nothing else.
        let menu_open = Popup::is_any_open(&ctx);
        let over = ui.rect_contains_pointer(area) && !menu_open;
        let (pos, pressed, down, shift, command) = ui.input(|i| {
            (
                i.pointer.hover_pos().or(i.pointer.latest_pos()),
                over && i.pointer.button_pressed(PointerButton::Primary),
                i.pointer.button_down(PointerButton::Primary),
                i.modifiers.shift,
                i.modifiers.command,
            )
        });
        let now = Instant::now();
        self.follow_burst(ui, now);
        let hit = |list: &[AlignPoint], p: Pos2| {
            let (numbers, places) = crosses(list, image);
            nearest(&places, p, HANDLE_RADIUS).map(|k| numbers[k])
        };
        let hover = pos.filter(|_| over).and_then(|p| hit(&list, p));
        let errors = &mut out.errors;

        // Pointer.
        if let Some(d) = &self.crosses {
            if down {
                if let Some(p) = pos {
                    let q = to_normalized(image, p);
                    let delta = [f64::from(q[0] - d.start[0]), f64::from(q[1] - d.start[1])];
                    // A click without a move writes nothing.
                    if delta != [0.0, 0.0] {
                        let places: Vec<_> = d.base.iter().map(|(i, model, at)| (*i, *model, [at[0] + delta[0], at[1] + delta[1]])).collect();
                        errors.extend(put(h, node, &d.key, &places).err());
                    }
                }
            } else {
                self.crosses = None;
            }
        } else if let Some((start, additive)) = self.frame {
            if !down {
                if let Some(p) = pos {
                    let (numbers, places) = crosses(&list, image);
                    if !additive {
                        selected.clear();
                    }
                    selected.extend(inside(&places, Rect::from_two_pos(start, p)).into_iter().map(|k| numbers[k]));
                }
                self.frame = None;
            }
        } else if pressed && let Some(p) = pos {
            self.nudge_burst = None;
            let start = to_normalized(image, p);
            if let Some(i) = hover {
                if shift {
                    toggle(&mut selected, i);
                } else if !selected.contains(&i) {
                    selected = BTreeSet::from([i]);
                }
                if selected.contains(&i) {
                    let base = selected.iter().filter_map(|i| Some((*i, list[*i].model, list[*i].place?))).collect();
                    self.crosses = Some(Drag { node, key: self.next_key(node), start, base });
                }
            } else if let Some(i) = next_to_place(&list, &selected).filter(|_| !shift && image.contains(p)) {
                // Put there, then moved until the button is released: one undo step.
                let (key, placed) = (self.next_key(node), (i, list[i].model, start.map(f64::from)));
                errors.extend(put(h, node, &key, &[placed]).err());
                selected = BTreeSet::from([i]);
                self.crosses = Some(Drag { node, key, start, base: vec![placed] });
            } else {
                self.frame = Some((p, shift));
                if !shift {
                    selected.clear();
                }
            }
        }

        // Keys: the arrows move by one pixel of the output, ten times less with Shift.
        if keyboard && !menu_open && self.crosses.is_none() {
            let (delete, wire) = ui.input_mut(|i| (i.consume_key(Modifiers::NONE, Key::Delete), i.consume_key(Modifiers::NONE, Key::F)));
            if wire {
                let mut state = shared.lock();
                state.wire_off = !state.wire_off;
            }
            if delete {
                let doomed = hover.map_or_else(|| selected.clone(), |i| BTreeSet::from([i]));
                self.nudge_burst = None;
                errors.extend(points::edit(h, node, None, points::without(&list, doomed)).err());
                selected.clear();
            }
            let dir = if command || delete { [0.0, 0.0] } else { super::arrows(ui) };
            if dir != [0.0, 0.0] {
                errors.extend(self.nudge_crosses(h, node, &selected, dir, size, shift, now).err());
            }
        }

        // Right click: on a cross, its menu.
        if response.secondary_clicked() {
            self.cross_menu = pos.and_then(|p| hit(&list, p));
            if let Some(i) = self.cross_menu {
                selected = BTreeSet::from([i]);
            }
        }
        if let Some(i) = self.cross_menu.filter(|i| *i < list.len()) {
            let change = self.cross_menu(&response, i, &list[i]);
            if let Some(change) = change {
                let edit = |h: &mut History| match change {
                    Change::Redo => points::edit(h, node, None, points::on_point(&list, i, |p| p.place = None)),
                    Change::Toggle => points::edit(h, node, None, points::on_point(&list, i, |p| p.off = !p.off)),
                    Change::Remove => points::edit(h, node, None, points::without(&list, BTreeSet::from([i]))),
                };
                errors.extend(edit(h).err());
                if matches!(change, Change::Remove) {
                    selected.clear();
                }
            }
        }

        // Drawing, from the list as it is after this frame's edits.
        if let Ok(edited) = points::read(h.graph(), node) {
            list = edited;
        }
        let mut state = shared.lock();
        let status = state.status(h.graph(), node, &list);
        selected.retain(|i| *i < list.len());
        state.select(node, selected.clone());
        let wire = state.wires.get(&node).filter(|_| !state.wire_off).cloned();
        let solving = state.is_solving(node);
        drop(state);

        let p = ui.painter().with_clip_rect(area);
        // On the output window, the bar says it. In the bar of the viewer, a line more would move
        // the image under the pointer.
        if self.surface == super::Surface::Viewer {
            let at = area.min + Vec2::splat(theme::SPACE_XS);
            theme::paint_overlay(&p, at, area.width() - 2.0 * theme::SPACE_XS, &self.cross_lines(&ctx, h.graph(), node));
        }
        let lens = status.solution().map(|s| Lens::new(&s.settings, status.aspect()));
        if let Some((lens, wire)) = lens.as_ref().zip(wire) {
            paint_wire(&p, image, lens, &wire, Stroke::new(theme::STROKE_ACCENT, theme::ACCENT));
        }
        let aim = next_to_place(&list, &selected).filter(|_| self.crosses.is_none() && hover.is_none() && !shift);
        draw_crosses(&p, area, image, &list, &status, &selected, hover, lens.as_ref());
        if let (Some(i), Some(q)) = (aim, pos.filter(|q| over && image.contains(*q))) {
            // The number of the cross a click puts there.
            label(&p, area, q, arm(image), &(i + 1).to_string(), theme::ACCENT);
        }
        if let (Some((start, _)), Some(p)) = (self.frame, pos) {
            super::draw_selection_frame(ui, Rect::from_two_pos(start, p));
        }
        if over {
            ctx.set_cursor_icon(match (&self.crosses, hover) {
                (Some(_), _) => CursorIcon::None,
                (None, Some(_)) => CursorIcon::Grab,
                (None, None) => CursorIcon::Crosshair,
            });
        }
        let keys = ui.input(|i| !i.keys_down.is_empty() || i.events.iter().any(|e| matches!(e, egui::Event::Key { .. })));
        if pressed || down || keys || hover.is_some() || menu_open || solving || response.secondary_clicked() {
            ctx.request_repaint();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn nudge_crosses(&mut self, h: &mut History, node: NodeId, selected: &BTreeSet<usize>, dir: [f32; 2], size: (u32, u32), fine: bool, now: Instant) -> Result<(), String> {
        let step = pixel_step(size, fine);
        let list = points::read(h.graph(), node)?;
        let moved = |at: [f64; 2]| [0, 1].map(|k| (at[k] + f64::from(dir[k]) * f64::from(step[k])).clamp(0.0, 1.0));
        let places: Vec<_> = selected.iter().filter_map(|i| list.get(*i).and_then(|p| Some((*i, p.model, p.place?)))).map(|(i, m, at)| (i, m, moved(at))).collect();
        if places.iter().all(|(i, _, at)| list[*i].place == Some(*at)) {
            return Ok(());
        }
        let key = self.burst_key(node, now);
        put(h, node, &key, &places).map(|_| ())
    }

    fn cross_menu(&self, response: &egui::Response, i: usize, point: &AlignPoint) -> Option<Change> {
        let mut change = None;
        Popup::context_menu(response).show(|ui| {
            ui.label(RichText::new(t!("projector_align.point", point = i + 1)).strong());
            if ui.button(t!("projector_align.redo_place")).clicked() {
                change = Some(Change::Redo);
            }
            if ui.button(if point.off { t!("projector_align.enable") } else { t!("projector_align.disable") }).clicked() {
                change = Some(Change::Toggle);
            }
            if ui.add(egui::Button::new(t!("projector_align.remove")).shortcut_text(t!("mapping.surfaces.key_delete"))).clicked() {
                change = Some(Change::Remove);
            }
        });
        change
    }
}

/// Choice in the menu of a cross.
enum Change {
    Redo,
    Toggle,
    Remove,
}

fn arm(image: Rect) -> f32 {
    (image.height() * ARM_PART).clamp(ARM_MIN, ARM_MAX)
}

#[allow(clippy::too_many_arguments)]
fn draw_crosses(p: &Painter, area: Rect, image: Rect, list: &[AlignPoint], status: &Status, selected: &BTreeSet<usize>, hover: Option<usize>, lens: Option<&Lens>) {
    let arm = arm(image);
    for (i, point) in list.iter().enumerate() {
        let Some(place) = point.place else { continue };
        let (at, on) = (on_screen(image, place), selected.contains(&i));
        let suspect = status.suspect() == Some(i);
        let color = if point.off || suspect || !on { point_color(point, suspect) } else { theme::ACCENT };
        // Where the projector found puts the vertex: the distance is the error.
        if !point.off
            && let Some(q) = lens.and_then(|l| l.image(point.model))
        {
            let q = on_screen(image, q);
            if q.distance(at) > theme::STROKE_STRONG {
                p.line_segment([at, q], Stroke::new(theme::STROKE + theme::HANDLE_HALO, Color32::from_black_alpha(200)));
                p.line_segment([at, q], Stroke::new(theme::STROKE, theme::WARNING));
                p.circle_stroke(q, theme::HANDLE_RADIUS, Stroke::new(theme::STROKE, theme::WARNING));
            }
        }
        let width = if on || hover == Some(i) { theme::STROKE_STRONG } else { theme::STROKE_ACCENT };
        let arms = [Vec2::X, -Vec2::X, Vec2::Y, -Vec2::Y].map(|d| [at + d * HOLE, at + d * arm]);
        for (width, color) in [(width + theme::HANDLE_HALO, Color32::from_black_alpha(200)), (width, color)] {
            for a in arms {
                p.line_segment(a, Stroke::new(width, color));
            }
            if on || suspect {
                p.circle_stroke(at, arm * 0.6, Stroke::new(width, color));
            }
        }
        let (state, _) = point_state(point, status.error(i), suspect);
        let text = if point.off || suspect || status.error(i).is_some() { format!("{}  {state}", i + 1) } else { (i + 1).to_string() };
        label(p, area, at, arm, &text, color);
    }
}

/// Text beside a cross at `at`, on a dark band kept inside `area`.
fn label(p: &Painter, area: Rect, at: Pos2, arm: f32, text: &str, color: Color32) {
    let font = FontId::proportional((arm * 0.8).clamp(theme::TEXT_BODY, theme::TEXT_TITLE));
    let galley = p.layout_no_wrap(text.to_owned(), font, color);
    let size = galley.size() + 2.0 * vec2(theme::SPACE_XS, 0.0);
    let gap = Vec2::splat(theme::SPACE_XS);
    let mut band = Align2::LEFT_BOTTOM.anchor_size(at + vec2(gap.x, -gap.y), size);
    if band.right() > area.right() {
        band = band.translate(vec2(-size.x - 2.0 * gap.x, 0.0));
    }
    if band.top() < area.top() {
        band = band.translate(vec2(0.0, size.y + 2.0 * gap.y));
    }
    p.rect_filled(band, theme::RADIUS_SMALL, theme::OVERLAY);
    p.galley(band.min + vec2(theme::SPACE_XS, 0.0), galley, color);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync;
    use projekt_graph::{Command, Graph};

    /// The output window: 800 x 400 screen points, for an output of 1600 x 800 pixels.
    fn area() -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 400.0))
    }
    const SIZE: (u32, u32) = (1600, 800);

    /// Three points on the model; the first two are placed on the image, the third is not.
    const MODELS: [[f64; 3]; 3] = [[-3.0, -2.0, 0.0], [3.0, -2.0, 0.0], [0.0, 1.0, 2.0]];

    fn setup(placed: &[Option<[f64; 2]>]) -> (History, NodeId) {
        let mut h = History::new(Graph::new());
        let n = sync::apply(&mut h, Command::AddNode { kind: points::KIND.into(), position: [0.0, 0.0], name: None }, None).unwrap().unwrap();
        let list: Vec<AlignPoint> = placed.iter().enumerate().map(|(i, place)| AlignPoint { model: MODELS[i], place: *place, off: false }).collect();
        points::edit(&mut h, n, None, |all| *all = list).unwrap();
        (h, n)
    }

    /// Screen position of a normalized place of the image.
    fn at(q: [f64; 2]) -> Pos2 {
        let area = area();
        pos2(area.min.x + (q[0] * f64::from(area.width())) as f32, area.min.y + (q[1] * f64::from(area.height())) as f32)
    }

    fn places(h: &History, n: NodeId) -> Vec<Option<[f64; 2]>> {
        points::read(h.graph(), n).unwrap().iter().map(|p| p.place).collect()
    }

    fn moved(p: Pos2) -> egui::Event {
        egui::Event::PointerMoved(p)
    }

    fn button(p: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
    }

    fn key(key: Key) -> egui::Event {
        egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }
    }

    /// One frame of the mode on `node`, with the given input events.
    fn frame(ctx: &egui::Context, m: &mut Mapping, h: &mut History, node: NodeId, events: Vec<egui::Event>) -> Outcome {
        let input = egui::RawInput { events, ..Default::default() };
        let mut out = Outcome::default();
        let mut output = ctx.run_ui(input, |ui| m.show_crosses(ui, area(), area(), SIZE, h, node, true, &mut out));
        output.textures_delta.clear();
        assert!(out.errors.is_empty(), "{:?}", out.errors);
        out
    }

    /// Pointer moved along `path` with the button held, one frame per point, then released there.
    fn drag(ctx: &egui::Context, m: &mut Mapping, h: &mut History, node: NodeId, path: &[Pos2]) {
        for p in path {
            frame(ctx, m, h, node, vec![moved(*p)]);
        }
        let end = *path.last().unwrap();
        frame(ctx, m, h, node, vec![moved(end), button(end, false)]);
    }

    fn select(ctx: &egui::Context, node: NodeId, ids: &[usize]) {
        Shared::of(ctx).lock().select(node, ids.iter().copied().collect());
    }

    /// Dragging a cross is one gesture: one undo step takes the cross back to where it was.
    #[test]
    fn dragging_a_cross_is_one_undo_step() {
        let ctx = egui::Context::default();
        let (mut h, n) = setup(&[Some([0.25, 0.5]), Some([0.75, 0.5]), None]);
        let before = places(&h, n);
        let mut m = Mapping::default();
        let start = at([0.25, 0.5]);
        frame(&ctx, &mut m, &mut h, n, vec![moved(start), button(start, true)]);
        assert!(m.crosses.is_some(), "the press takes the cross");
        let path: Vec<Pos2> = (1..=5).map(|k| start + vec2(8.0 * k as f32, 4.0 * k as f32)).collect();
        drag(&ctx, &mut m, &mut h, n, &path);
        assert!(m.crosses.is_none());
        let after = places(&h, n);
        let [x, y] = after[0].unwrap();
        // 40 and 20 screen points: 0.05 of the image each way.
        assert!((x - 0.30).abs() < 1e-6 && (y - 0.55).abs() < 1e-6, "{x} {y}");
        assert_eq!(after[1], before[1]);
        h.undo().unwrap();
        assert_eq!(places(&h, n), before, "one undo takes back the whole drag");
    }

    /// A click on an empty place puts the first point still to place there, and the press moves it
    /// until the button is released: one undo step.
    #[test]
    fn a_click_places_the_next_point_where_it_is() {
        let ctx = egui::Context::default();
        let (mut h, n) = setup(&[Some([0.25, 0.5]), Some([0.75, 0.5]), None]);
        let mut m = Mapping::default();
        let p = at([0.5, 0.2]);
        frame(&ctx, &mut m, &mut h, n, vec![moved(p), button(p, true)]);
        frame(&ctx, &mut m, &mut h, n, vec![moved(p), button(p, false)]);
        let placed = places(&h, n);
        let [x, y] = placed[2].expect("the third point is placed at the click");
        assert!((x - 0.5).abs() < 1e-3 && (y - 0.2).abs() < 1e-3, "{x} {y}");
        assert_eq!(placed[0..2], [Some([0.25, 0.5]), Some([0.75, 0.5])]);
        assert_eq!(Shared::of(&ctx).lock().selected(n, 3), BTreeSet::from([2]));
        h.undo().unwrap();
        assert_eq!(places(&h, n)[2], None, "one undo removes the placement");
    }

    /// Arrows held in a row are one undo step: each one moves one output pixel.
    #[test]
    fn a_burst_of_arrows_is_one_undo_step() {
        let ctx = egui::Context::default();
        let (mut h, n) = setup(&[Some([0.25, 0.5]), Some([0.75, 0.5]), None]);
        select(&ctx, n, &[1]);
        let before = places(&h, n);
        let mut m = Mapping::default();
        for _ in 0..3 {
            frame(&ctx, &mut m, &mut h, n, vec![key(Key::ArrowRight)]);
        }
        let [x, _] = places(&h, n)[1].unwrap();
        assert!((x - (0.75 + 3.0 / 1600.0)).abs() < 1e-9, "{x}");
        assert_eq!(places(&h, n)[0], before[0]);
        h.undo().unwrap();
        assert_eq!(places(&h, n), before, "the burst is one step");
    }

    /// Delete removes the selected points; undo brings them back.
    #[test]
    fn delete_removes_the_selected_points_and_undo_brings_them_back() {
        let ctx = egui::Context::default();
        let (mut h, n) = setup(&[Some([0.25, 0.5]), Some([0.75, 0.5]), None]);
        let before = places(&h, n);
        select(&ctx, n, &[1]);
        let mut m = Mapping::default();
        frame(&ctx, &mut m, &mut h, n, vec![key(Key::Delete)]);
        let models: Vec<[f64; 3]> = points::read(h.graph(), n).unwrap().iter().map(|p| p.model).collect();
        assert_eq!(models, vec![MODELS[0], MODELS[2]]);
        h.undo().unwrap();
        assert_eq!(places(&h, n), before);
    }

    /// A list changed during a drag (here a point before the dragged one is removed) is never
    /// overwritten: the dragged cross is not moved again, and the point now at its index is kept.
    #[test]
    fn a_list_changed_during_a_drag_is_not_overwritten() {
        let ctx = egui::Context::default();
        let (mut h, n) = setup(&[Some([0.25, 0.5]), Some([0.5, 0.5]), Some([0.75, 0.5])]);
        let mut m = Mapping::default();
        let start = at([0.5, 0.5]);
        frame(&ctx, &mut m, &mut h, n, vec![moved(start), button(start, true)]);
        frame(&ctx, &mut m, &mut h, n, vec![moved(start + vec2(20.0, 0.0))]);
        // Another writer removes the first point while the button is held.
        let list = points::read(h.graph(), n).unwrap();
        points::edit(&mut h, n, None, points::without(&list, BTreeSet::from([0]))).unwrap();
        let during = places(&h, n);
        assert_eq!(during.len(), 2);
        drag(&ctx, &mut m, &mut h, n, &[start + vec2(60.0, 0.0), start + vec2(90.0, 30.0)]);
        assert_eq!(places(&h, n), during, "the list as the other writer left it");
        let models: Vec<[f64; 3]> = points::read(h.graph(), n).unwrap().iter().map(|p| p.model).collect();
        assert_eq!(models, vec![MODELS[1], MODELS[2]]);
    }
}
