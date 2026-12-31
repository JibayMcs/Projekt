//! The mapping mode on `texture.surfaces`: pointer, keys, context menu and drawing. The editing
//! itself is in [`super::surfaces`].

use std::collections::BTreeSet;
use std::time::Instant;

use egui::{Align2, Color32, CursorIcon, FontId, Key, Modifiers, Painter, PointerButton, Popup, Pos2, Rect, Response, Sense, Shape as Paint, Stroke, Ui, Vec2, pos2, vec2};
use projekt_graph::surfaces::{Shape, Surface};
use projekt_graph::{History, NodeId};
use projekt_i18n::t;

use super::geometry::{HANDLE_RADIUS, LINE_TOLERANCE, inside, nearest, nearest_segment, pixel_step, to_normalized, to_screen, toggle};
use super::snap::Guide;
use super::surfaces::{Action, CLICK_SLOP, Grip, View, bounds, choose, outline, read, segments, stack_at, write};
use super::{Mapping, Outcome};
use crate::theme;

/// A numbered handle has the same size relative to the projection whatever its definition: this
/// part of the height of the image, within the limits below.
const HANDLE_PART: f32 = 1.0 / 54.0;
const HANDLE_MIN: f32 = theme::SPACE_M + theme::SPACE_2XS;
const HANDLE_MAX: f32 = theme::SPACE_2XL;
/// Under this radius the numbers are only written on the handles in use.
const NUMBER_MIN: f32 = theme::SPACE_M;
/// Length of the dashes and of their gaps.
const DASH: f32 = theme::SPACE_S;

const SHAPES: [Shape; 5] = [Shape::Quad, Shape::Triangle, Shape::Ellipse, Shape::Polygon, Shape::Grid];

/// What is under the pointer, for the active surface.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Hit {
    Rotate,
    Scale,
    Point(usize),
    /// Segment, and the position along it.
    Edge(usize, f32),
    Body,
}

/// Handles of the active surface as they are shown.
struct Handles {
    radius: f32,
    /// Reach of the pointer around a handle.
    reach: f32,
    points: Vec<Pos2>,
    rotate: Pos2,
    scale: Pos2,
}

impl Handles {
    fn new(s: &Surface, area: Rect, image: Rect) -> Self {
        let exact: Vec<Pos2> = s.points.iter().map(|p| to_screen(image, *p)).collect();
        // Close points (a dense grid, a tiny surface) get smaller handles, that never touch.
        let spacing = segments(s).iter().map(|(a, b)| exact[*a].distance(exact[*b])).fold(f32::INFINITY, f32::min);
        let radius = (image.height() * HANDLE_PART).clamp(HANDLE_MIN, HANDLE_MAX).min(spacing * 0.4).max(theme::HANDLE_RADIUS);
        // A handle outside the window, or on its border, is shown whole at the nearest place inside.
        let shown = area.shrink(radius + theme::HANDLE_HALO + theme::HANDLE_RING_GAP);
        let keep = |p: Pos2| if shown.is_positive() { shown.clamp(p) } else { p };
        let frame = Rect::from_points(&exact);
        let gap = 2.0 * radius + theme::SPACE_L;
        let above = frame.center_top() - vec2(0.0, gap);
        let rotate = if above.y >= shown.top() { above } else { frame.center_top() + vec2(0.0, gap) };
        let outside = frame.right_bottom() + Vec2::splat(gap * 0.75);
        let scale = if shown.contains(outside) { outside } else { frame.right_bottom() - Vec2::splat(gap) };
        Self {
            radius,
            reach: radius.max(HANDLE_RADIUS).min((spacing * 0.45).max(theme::HANDLE_RADIUS)),
            points: exact.into_iter().map(keep).collect(),
            rotate: keep(rotate),
            scale: keep(scale),
        }
    }

    fn hit(&self, s: &Surface, image: Rect, p: Pos2) -> Option<Hit> {
        let tools = [self.rotate, self.scale];
        let tool = if s.locked { None } else { nearest(&tools, p, self.radius.max(HANDLE_RADIUS)) };
        let point = nearest(&self.points, p, self.reach);
        match (tool, point) {
            (Some(t), Some(i)) if self.points[i].distance(p) <= tools[t].distance(p) => return Some(Hit::Point(i)),
            (Some(0), _) => return Some(Hit::Rotate),
            (Some(_), _) => return Some(Hit::Scale),
            (None, Some(i)) => return Some(Hit::Point(i)),
            (None, None) => {}
        }
        let exact: Vec<Pos2> = s.points.iter().map(|q| to_screen(image, *q)).collect();
        nearest_segment(&exact, &segments(s), p, LINE_TOLERANCE)
            .map(|(k, t)| Hit::Edge(k, t))
            .or_else(|| s.contains(to_normalized(image, p)).then_some(Hit::Body))
    }
}

/// State of the pointer and of the keyboard this frame.
struct Input {
    pos: Option<Pos2>,
    pressed: bool,
    down: bool,
    double: bool,
    shift: bool,
    suspend: bool,
}

impl Mapping {
    /// One frame of the mode on the surfaces of `node`, the image and the banner being drawn.
    /// `covered`: part of the area under the banner.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn show_surfaces(&mut self, ui: &mut Ui, area: Rect, image: Rect, size: (u32, u32), covered: Rect, h: &mut History, node: NodeId, keyboard: bool, out: &mut Outcome) {
        // An unreadable list: said by the bar, and nothing can be edited.
        let Ok(mut surfaces) = read(h.graph(), node) else { return self.surfaces.reset() };
        if self.surfaces.gesture.as_ref().is_some_and(|g| g.node != node) {
            self.surfaces.gesture = None;
        }
        // The surface chosen before (in the panel, or in a previous use of the mode).
        if !self.surfaces.started
            && let Some(&id) = self.chosen.get(&node)
            && id.is_none_or(|id| surfaces.iter().any(|s| s.id == id))
        {
            self.surfaces.restore(id);
        }
        self.surfaces.follow(&surfaces);

        let response = ui.interact(area, egui::Id::unique("mapping-surfaces"), Sense::click());
        // A click that closes a menu does nothing else.
        let menu_open = Popup::is_any_open(ui.ctx());
        let over = ui.rect_contains_pointer(area) && !menu_open;
        let input = ui.input(|i| Input {
            pos: i.pointer.hover_pos().or(i.pointer.latest_pos()),
            pressed: over && i.pointer.button_pressed(PointerButton::Primary),
            down: i.pointer.button_down(PointerButton::Primary),
            double: over && i.pointer.button_double_clicked(PointerButton::Primary),
            shift: i.modifiers.shift,
            suspend: i.modifiers.command,
        });
        let now = Instant::now();
        self.follow_burst(ui, now);

        let errors = &mut out.errors;
        let view = View { image, size, snap: !self.surfaces.snap_off && !input.suspend, steps: input.shift };
        self.point(h, node, &surfaces, area, view, &input, errors);
        if keyboard && !menu_open && self.surfaces.gesture.is_none() {
            let action = self.surface_keys(ui, &surfaces);
            if let Some(a) = action {
                errors.extend(self.surfaces.run(h, node, a).err());
            }
            let dir = if input.suspend { [0.0, 0.0] } else { super::arrows(ui) };
            if dir != [0.0, 0.0] {
                let step = pixel_step(size, input.shift);
                errors.extend(self.nudge_surface(h, node, [dir[0] * step[0], dir[1] * step[1]], now).err());
            }
        }
        // Right click: on a surface under the pointer that is not active, it chooses it first.
        if response.secondary_clicked()
            && let Some(p) = input.pos
        {
            self.surfaces.menu_at = p;
            let stack = stack_at(&surfaces, image, p);
            let on_active = self.active_hit(&surfaces, area, image, p);
            if on_active.is_none() {
                self.surfaces.activate(choose(&stack, None, false));
            }
            if let Some(Hit::Point(i)) = on_active
                && !self.surfaces.points.contains(&i)
            {
                self.surfaces.points = BTreeSet::from([i]);
            }
        }
        if let Some(action) = self.surface_menu(&response, &surfaces, area, image) {
            errors.extend(self.surfaces.run(h, node, action).err());
        }

        // Drawing, from the list as it is after this frame's edits.
        if let Ok(edited) = read(h.graph(), node) {
            surfaces = edited;
        }
        self.surfaces.follow(&surfaces);
        self.keep_choice(node);
        let hover = input.pos.filter(|_| over && self.surfaces.gesture.is_none() && self.frame.is_none());
        self.draw_surfaces(ui, area, image, size, covered, &surfaces, hover);
        if let (Some((start, _)), Some(p)) = (self.frame, input.pos) {
            super::draw_selection_frame(ui, Rect::from_two_pos(start, p));
        }
        let keys = ui.input(|i| !i.keys_down.is_empty() || i.events.iter().any(|e| matches!(e, egui::Event::Key { .. })));
        if input.pressed || input.down || keys || hover.is_some() || menu_open || response.secondary_clicked() {
            ui.ctx().request_repaint();
        }
    }

    /// Places of the handles of the active surface, that the controls must leave free.
    pub(super) fn surface_handles(&self, h: &History, node: NodeId, area: Rect, image: Rect) -> Vec<Pos2> {
        let surfaces = read(h.graph(), node).unwrap_or_default();
        let Some(i) = self.surfaces.active_in(&surfaces) else { return Vec::new() };
        let handles = Handles::new(&surfaces[i], area, image);
        handles.points.into_iter().chain([handles.rotate, handles.scale]).collect()
    }

    fn active_hit(&self, surfaces: &[Surface], area: Rect, image: Rect, p: Pos2) -> Option<Hit> {
        let s = &surfaces[self.surfaces.active_in(surfaces)?];
        Handles::new(s, area, image).hit(s, image, p)
    }

    /// Pointer: a press takes what is under it, a release without a move is a click.
    #[allow(clippy::too_many_arguments)]
    fn point(&mut self, h: &mut History, node: NodeId, surfaces: &[Surface], area: Rect, view: View, input: &Input, errors: &mut Vec<String>) {
        let Some(p) = input.pos else { return };
        if let Some(g) = self.surfaces.gesture.clone() {
            if input.down {
                errors.extend(self.surfaces.drag_to(h, p, view).err());
                return;
            }
            self.surfaces.gesture = None;
            self.surfaces.guides.clear();
            if !g.dragged {
                self.click(h, node, surfaces, area, view.image, &g, input, errors);
            }
            return;
        }
        if let Some((start, additive)) = self.frame {
            if !input.down {
                self.frame = None;
                self.select_in(surfaces, view.image, Rect::from_two_pos(start, p), start.distance(p) > CLICK_SLOP, additive);
            }
            return;
        }
        if !input.pressed {
            return;
        }
        self.nudge_burst = None;
        let hit = self.active_hit(surfaces, area, view.image, p);
        let (grip, chose) = match hit {
            Some(Hit::Rotate) => (Grip::Rotate, false),
            Some(Hit::Scale) => (Grip::Scale, false),
            Some(Hit::Point(i)) => {
                if input.shift {
                    toggle(&mut self.surfaces.points, i);
                } else if !self.surfaces.points.contains(&i) {
                    self.surfaces.points = BTreeSet::from([i]);
                }
                if !self.surfaces.points.contains(&i) {
                    return;
                }
                (Grip::Points, input.shift)
            }
            Some(Hit::Edge(k, _)) => {
                let ends = self.surfaces.active_in(surfaces).and_then(|i| segments(&surfaces[i]).get(k).copied());
                if !input.shift {
                    self.surfaces.points.clear();
                }
                self.surfaces.points.extend(ends.into_iter().flat_map(|(a, b)| [a, b]));
                (Grip::Points, input.shift)
            }
            // With Shift, a rectangle can start on a surface: one that covers the output leaves no other place.
            _ if input.shift => {
                self.frame = Some((p, true));
                return;
            }
            Some(Hit::Body) => {
                self.surfaces.points.clear();
                (Grip::Body, false)
            }
            None => {
                let Some(id) = choose(&stack_at(surfaces, view.image, p), None, false) else {
                    self.frame = Some((p, false));
                    return;
                };
                self.surfaces.activate(Some(id));
                (Grip::Body, true)
            }
        };
        let key = self.next_key(node);
        self.surfaces.press(node, surfaces, grip, p, key, chose);
    }

    /// A click on the active surface, or on the one this click has just chosen.
    #[allow(clippy::too_many_arguments)]
    fn click(&mut self, h: &mut History, node: NodeId, surfaces: &[Surface], area: Rect, image: Rect, g: &super::surfaces::Gesture, input: &Input, errors: &mut Vec<String>) {
        let p = g.start;
        // Double click on an edge of a polygon: a corner there.
        if input.double
            && let Some(Hit::Edge(k, t)) = self.active_hit(surfaces, area, image, p)
            && self.surfaces.active_in(surfaces).is_some_and(|i| surfaces[i].shape == Shape::Polygon && !surfaces[i].locked)
        {
            errors.extend(self.surfaces.run(h, node, Action::InsertPoint(k, t)).err());
            return;
        }
        let repeated = self.surfaces.last_click.is_some_and(|q| q.distance(p) <= CLICK_SLOP);
        self.surfaces.last_click = Some(p);
        // A tool, a point or an edge clicked once stays selected on its surface.
        let chooses = match g.grip {
            Grip::Body => true,
            Grip::Points => repeated,
            Grip::Rotate | Grip::Scale => false,
        };
        if g.chose || !chooses {
            return;
        }
        let id = choose(&stack_at(surfaces, image, p), self.surfaces.active, repeated);
        if id.is_some() && id != self.surfaces.active {
            self.surfaces.activate(id);
        }
    }

    /// End of a selection rectangle: the points of the active surface inside it, or of the top
    /// surface that has some. `drawn` is false for a mere click beside the surfaces.
    fn select_in(&mut self, surfaces: &[Surface], image: Rect, frame: Rect, drawn: bool, additive: bool) {
        self.surfaces.last_click = None;
        if !drawn {
            if !additive {
                self.surfaces.activate(None);
            }
            return;
        }
        let picked = |s: &Surface| inside(&s.points.iter().map(|q| to_screen(image, *q)).collect::<Vec<_>>(), frame);
        let active = self.surfaces.active_in(surfaces).map(|i| &surfaces[i]);
        let found = active.into_iter().chain(surfaces.iter().rev().filter(|s| s.visible)).map(|s| (s.id, picked(s))).find(|(_, v)| !v.is_empty());
        let Some((id, points)) = found else {
            if !additive {
                self.surfaces.points.clear();
            }
            return;
        };
        if self.surfaces.active != Some(id) {
            self.surfaces.activate(Some(id));
        } else if !additive {
            self.surfaces.points.clear();
        }
        self.surfaces.points.extend(points);
    }

    /// Arrow keys: the same bursts, hence the same undo steps, as on the other nodes.
    pub(super) fn nudge_surface(&mut self, h: &mut History, node: NodeId, delta: [f32; 2], now: Instant) -> Result<(), String> {
        let surfaces = read(h.graph(), node)?;
        let Some(moved) = self.surfaces.nudged(&surfaces, delta) else { return Ok(()) };
        self.surfaces.last_click = None;
        let key = self.burst_key(node, now);
        write(h, node, &moved, Some(&key))
    }

    fn surface_keys(&mut self, ui: &Ui, surfaces: &[Surface]) -> Option<Action> {
        let editor = &mut self.surfaces;
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::S) {
                editor.snap_off = !editor.snap_off;
            }
            if i.consume_key(Modifiers::COMMAND, Key::D) {
                Some(Action::Duplicate)
            } else if i.consume_key(Modifiers::NONE, Key::N) {
                Some(Action::Add(Shape::Quad, None))
            } else if i.consume_key(Modifiers::NONE, Key::L) {
                Some(Action::ToggleLock)
            } else if i.consume_key(Modifiers::SHIFT, Key::PageUp) {
                Some(Action::ToTop)
            } else if i.consume_key(Modifiers::SHIFT, Key::PageDown) {
                Some(Action::ToBottom)
            } else if i.consume_key(Modifiers::NONE, Key::PageUp) {
                Some(Action::Up)
            } else if i.consume_key(Modifiers::NONE, Key::PageDown) {
                Some(Action::Down)
            } else if i.consume_key(Modifiers::NONE, Key::Delete) {
                Some(Action::Remove)
            } else {
                None
            }
        })
        // Delete removes the selected corners of a polygon, else the surface.
        .map(|a| if a == Action::Remove && editor.takes_corners(surfaces) { Action::RemovePoints } else { a })
    }

    /// Context menu: actions on the active surface, then the surfaces that can be added there.
    fn surface_menu(&mut self, response: &Response, surfaces: &[Surface], area: Rect, image: Rect) -> Option<Action> {
        let editor = &self.surfaces;
        let at = editor.menu_at;
        let mut chosen = None;
        Popup::context_menu(response).show(|ui| {
            if let Some(i) = editor.active_in(surfaces) {
                let s = &surfaces[i];
                let last = surfaces.len() - 1;
                ui.label(egui::RichText::new(title(i, s)).strong());
                let mut item = |ui: &mut Ui, enabled: bool, text: String, keys: &str, action: Action| {
                    let button = egui::Button::new(text).shortcut_text(keys);
                    let r = ui.add_enabled(enabled, button);
                    let r = if s.locked { r.on_disabled_hover_text(t!("mapping.surfaces.locked_tooltip")) } else { r };
                    if r.clicked() {
                        chosen = Some(action);
                    }
                };
                item(ui, true, t!("mapping.surfaces.duplicate"), "Ctrl+D", Action::Duplicate);
                item(ui, true, if s.locked { t!("mapping.surfaces.unlock") } else { t!("mapping.surfaces.lock") }, "L", Action::ToggleLock);
                let whole = !editor.takes_corners(surfaces);
                let delete = t!("mapping.surfaces.key_delete");
                item(ui, !s.locked, t!("mapping.surfaces.remove"), if whole { &delete } else { "" }, Action::Remove);
                if s.shape == Shape::Polygon {
                    ui.separator();
                    if let Some(Hit::Edge(k, t)) = Handles::new(s, area, image).hit(s, image, at) {
                        item(ui, !s.locked, t!("mapping.surfaces.insert_point"), "", Action::InsertPoint(k, t));
                    }
                    item(ui, !s.locked && editor.can_remove_points(s), t!("mapping.surfaces.remove_points"), if whole { "" } else { &delete }, Action::RemovePoints);
                }
                ui.separator();
                let (up, down) = (t!("mapping.surfaces.key_page_up"), t!("mapping.surfaces.key_page_down"));
                item(ui, i < last, t!("mapping.surfaces.to_top"), &t!("mapping.surfaces.key_shift", key = up), Action::ToTop);
                item(ui, i < last, t!("mapping.surfaces.up"), &up, Action::Up);
                item(ui, i > 0, t!("mapping.surfaces.down"), &down, Action::Down);
                item(ui, i > 0, t!("mapping.surfaces.to_bottom"), &t!("mapping.surfaces.key_shift", key = down), Action::ToBottom);
                ui.separator();
            }
            if let Some(shape) = add_items(ui) {
                chosen = Some(Action::Add(shape, Some(to_normalized(image, at))));
            }
        });
        chosen
    }

    /// Controls of the surfaces in the bar of the mode: snapping, and adding a surface.
    pub(super) fn surface_controls(&mut self, ui: &mut Ui, h: &mut History, node: NodeId) -> Result<(), String> {
        let count = match read(h.graph(), node) {
            Ok(s) => s.len(),
            Err(e) => {
                ui.add(egui::Label::new(egui::RichText::new(e).color(theme::ERROR_TEXT)).wrap());
                return Ok(());
            }
        };
        let snap = format!("{} {}", egui_phosphor::regular::MAGNET, t!("mapping.surfaces.snap"));
        if ui.add(egui::Button::selectable(!self.surfaces.snap_off, snap).frame_when_inactive(true)).on_hover_text(t!("mapping.surfaces.snap_tooltip")).clicked() {
            self.surfaces.snap_off = !self.surfaces.snap_off;
        }
        let add = ui.button(format!("{} {}", egui_phosphor::regular::PLUS, t!("mapping.surfaces.add"))).on_hover_text(t!("mapping.surfaces.add_tooltip"));
        let shape = Popup::menu(&add).show(add_items).and_then(|r| r.inner);
        if count == 0 {
            ui.label(egui::RichText::new(t!("mapping.surfaces.empty")).color(theme::TEXT_SOFT));
        }
        match shape {
            Some(shape) => {
                let done = self.surfaces.run(h, node, Action::Add(shape, None));
                self.surfaces.started |= done.is_ok();
                self.keep_choice(node);
                done
            }
            None => Ok(()),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_surfaces(&self, ui: &Ui, area: Rect, image: Rect, size: (u32, u32), covered: Rect, surfaces: &[Surface], hover: Option<Pos2>) {
        let p = ui.painter().with_clip_rect(area);
        let editor = &self.surfaces;
        let active = editor.active_in(surfaces);
        let hit = hover.and_then(|q| self.active_hit(surfaces, area, image, q));
        // The surface a click would choose.
        let next = hover.filter(|_| hit.is_none()).and_then(|q| choose(&stack_at(surfaces, image, q), None, false));
        for (_, s) in surfaces.iter().enumerate().filter(|(i, _)| Some(*i) != active) {
            let color = if s.locked { theme::WARNING } else { Color32::WHITE };
            let width = if next == Some(s.id) { theme::STROKE_STRONG + theme::STROKE } else { theme::STROKE_ACCENT };
            contour(&p, image, &outline(s), Stroke::new(width, color), !s.visible);
        }
        // Under the handles, whose numbers stay readable.
        for g in &editor.guides {
            draw_guide(&p, image, *g);
        }
        if let Some(i) = active {
            self.draw_active(&p, area, image, size, covered, i, &surfaces[i], hit);
        }
        let locked = active.is_some_and(|i| surfaces[i].locked);
        let cursor = match (&editor.gesture, hit) {
            (Some(g), _) if locked && g.dragged => Some(CursorIcon::NotAllowed),
            (Some(g), _) if g.dragged => Some(CursorIcon::Grabbing),
            (_, Some(Hit::Body | Hit::Edge(..)) | None) if locked && hit.is_some() => Some(CursorIcon::NotAllowed),
            (_, Some(Hit::Body | Hit::Edge(..))) => Some(CursorIcon::Move),
            (_, Some(_)) => Some(CursorIcon::Grab),
            (_, None) => next.map(|_| CursorIcon::PointingHand),
        };
        if let Some(c) = cursor {
            ui.ctx().set_cursor_icon(c);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_active(&self, p: &Painter, area: Rect, image: Rect, size: (u32, u32), covered: Rect, index: usize, s: &Surface, hit: Option<Hit>) {
        let editor = &self.surfaces;
        let color = if s.locked { theme::WARNING } else { theme::ACCENT };
        let exact: Vec<Pos2> = s.points.iter().map(|q| to_screen(image, *q)).collect();
        if matches!(s.shape, Shape::Grid | Shape::Ellipse) {
            // Lines inside the grid, frame of the ellipse: what is dragged besides the outline.
            for (a, b) in segments(s) {
                line(p, exact[a], exact[b], Stroke::new(theme::STROKE, color), s.shape == Shape::Ellipse);
            }
        }
        contour(p, image, &outline(s), Stroke::new(theme::STROKE_STRONG + theme::STROKE, color), !s.visible);
        if let Some(Hit::Edge(k, _)) = hit
            && let Some(&(a, b)) = segments(s).get(k)
        {
            line(p, exact[a], exact[b], Stroke::new(2.0 * theme::STROKE_STRONG, color), false);
        }

        let handles = Handles::new(s, area, image);
        let r = handles.radius;
        let ring = r + theme::HANDLE_RING_GAP;
        let mut taken: Vec<Rect> = vec![covered];
        // While a point or the whole surface is dragged, the tools step aside.
        let grip = editor.gesture.as_ref().filter(|g| g.dragged).map(|g| g.grip);
        if !s.locked {
            for (at, icon, own, tool) in [(handles.rotate, egui_phosphor::regular::ARROW_CLOCKWISE, Grip::Rotate, Hit::Rotate), (handles.scale, egui_phosphor::regular::ARROWS_OUT, Grip::Scale, Hit::Scale)] {
                if grip.is_some_and(|g| g != own) {
                    continue;
                }
                let lit = grip == Some(own) || hit == Some(tool);
                let r = r.max(HANDLE_MIN);
                p.circle(at, r, if lit { color } else { theme::BACKGROUND_PANEL }, Stroke::new(theme::STROKE_ACCENT, color));
                p.text(at, Align2::CENTER_CENTER, icon, FontId::proportional((r * 1.3).max(theme::TEXT_MIN)), if lit { theme::BACKGROUND_PANEL } else { Color32::WHITE });
                taken.push(Rect::from_center_size(at, Vec2::splat(2.0 * r)));
            }
        }
        for (i, q) in handles.points.iter().enumerate() {
            let on = editor.points.contains(&i);
            let lit = on || hit == Some(Hit::Point(i));
            // The handle of a point beyond the window stays tied to it.
            if q.distance(exact[i]) > ring {
                line(p, *q, exact[i], Stroke::new(theme::STROKE, color), true);
            }
            p.circle_filled(*q, r + theme::HANDLE_HALO, Color32::from_black_alpha(220));
            p.circle(*q, r, if on { color } else { theme::BACKGROUND_PANEL }, Stroke::new(theme::STROKE_ACCENT, color));
            if lit {
                p.circle_stroke(*q, ring, Stroke::new(theme::STROKE_STRONG, if on { Color32::WHITE } else { color }));
            }
            if r >= NUMBER_MIN {
                let font = FontId::proportional((r * if s.points.len() > 99 { 0.9 } else { 1.25 }).max(theme::TEXT_MIN));
                p.text(*q, Align2::CENTER_CENTER, (i + 1).to_string(), font, if on { theme::BACKGROUND_PANEL } else { Color32::WHITE });
            }
            taken.push(Rect::from_center_size(*q, Vec2::splat(2.0 * ring)));
        }

        // Name and frame of the surface, coordinates of the point in use, in output pixels.
        let font = FontId::proportional((r * 1.25).clamp(theme::TEXT_BODY, theme::TEXT_TITLE));
        let point = match (hit, editor.points.len()) {
            (Some(Hit::Point(i)), _) if editor.gesture.is_none() => Some(i),
            (_, 1) => editor.points.first().copied(),
            _ => None,
        };
        if let Some(i) = point {
            let text = t!("mapping.surfaces.point", n = i + 1, x = pixels(s.points[i][0], size.0), y = pixels(s.points[i][1], size.1));
            let near = Rect::from_center_size(handles.points[i], Vec2::splat(2.0 * ring));
            taken.push(tag(p, area, near, &taken, &text, &font));
        }
        let [x0, y0, x1, y1] = bounds(&s.points);
        let name = title(index, s);
        let text = if point.is_some() {
            name
        } else {
            let place = t!("mapping.surfaces.frame", x = pixels(x0, size.0), y = pixels(y0, size.1), w = pixels(x1 - x0, size.0), h = pixels(y1 - y0, size.1));
            format!("{name}\n{place}")
        };
        tag(p, area, Rect::from_points(&exact).expand(ring), &taken, &text, &font);
    }
}

/// Name of a surface as shown on the image and in its menu, with its lock.
fn title(index: usize, s: &Surface) -> String {
    let lock = if s.locked { format!("{} ", egui_phosphor::regular::LOCK_SIMPLE) } else { String::new() };
    if s.name.is_empty() { format!("{lock}{}", t!("mapping.surfaces.unnamed", n = index + 1)) } else { format!("{lock}{}", s.name) }
}

fn pixels(v: f32, size: u32) -> String {
    let v = format!("{:.1}", v * size as f32);
    if v == "-0.0" { "0.0".into() } else { v }
}

/// The shapes that can be added.
fn add_items(ui: &mut Ui) -> Option<Shape> {
    let name = |s: Shape| match s {
        Shape::Quad => t!("mapping.surfaces.add_quad"),
        Shape::Triangle => t!("mapping.surfaces.add_triangle"),
        Shape::Ellipse => t!("mapping.surfaces.add_ellipse"),
        Shape::Polygon => t!("mapping.surfaces.add_polygon"),
        Shape::Grid => t!("mapping.surfaces.add_grid"),
    };
    SHAPES.into_iter().fold(None, |chosen, s| {
        let button = egui::Button::new(name(s)).shortcut_text(if s == Shape::Quad { "N" } else { "" });
        if ui.add(button).clicked() { Some(s) } else { chosen }
    })
}

/// A line over any image: on a dark halo.
fn line(p: &Painter, a: Pos2, b: Pos2, stroke: Stroke, dashed: bool) {
    p.line_segment([a, b], Stroke::new(stroke.width + theme::HANDLE_HALO, Color32::from_black_alpha(200)));
    if dashed {
        p.extend(Paint::dashed_line(&[a, b], stroke, DASH, DASH));
    } else {
        p.line_segment([a, b], stroke);
    }
}

/// Closed outline, on a dark halo.
fn contour(p: &Painter, image: Rect, points: &[[f32; 2]], stroke: Stroke, dashed: bool) {
    let mut ring: Vec<Pos2> = points.iter().map(|q| to_screen(image, *q)).collect();
    p.add(Paint::closed_line(ring.clone(), Stroke::new(stroke.width + theme::HANDLE_HALO, Color32::from_black_alpha(200))));
    if dashed {
        ring.extend(ring.first().copied());
        p.extend(Paint::dashed_line(&ring, stroke, DASH, DASH));
    } else {
        p.add(Paint::closed_line(ring, stroke));
    }
}

fn draw_guide(p: &Painter, image: Rect, g: Guide) {
    let stroke = Stroke::new(theme::STROKE_STRONG, theme::OK);
    match g {
        Guide::Point(q) => {
            let q = to_screen(image, q);
            let r = theme::SPACE_2XL;
            line(p, q - vec2(r, 0.0), q + vec2(r, 0.0), stroke, false);
            line(p, q - vec2(0.0, r), q + vec2(0.0, r), stroke, false);
        }
        Guide::Edge([a, b]) => line(p, to_screen(image, a), to_screen(image, b), stroke, false),
        Guide::X(x) => line(p, to_screen(image, [x, 0.0]), to_screen(image, [x, 1.0]), stroke, true),
        Guide::Y(y) => line(p, to_screen(image, [0.0, y]), to_screen(image, [1.0, y]), stroke, true),
    }
}

/// Text on a dark band beside `near`, inside `area`, where it covers the least of `taken`.
/// Returns the band.
fn tag(p: &Painter, area: Rect, near: Rect, taken: &[Rect], text: &str, font: &FontId) -> Rect {
    let galley = p.layout_no_wrap(text.to_owned(), font.clone(), Color32::WHITE);
    let band = place(area.shrink(theme::SPACE_2XS), near, taken, galley.size() + 2.0 * vec2(theme::SPACE_S, theme::SPACE_2XS));
    p.rect_filled(band, theme::RADIUS_SMALL, theme::OVERLAY);
    p.galley(band.min + vec2(theme::SPACE_S, theme::SPACE_2XS), galley, Color32::WHITE);
    band
}

/// Place of a band of `size` around `near`: under it, above, on its sides, at its corners, or in its middle.
fn place(area: Rect, near: Rect, taken: &[Rect], size: Vec2) -> Rect {
    let gap = theme::SPACE_XS;
    let (c, half) = (near.center(), size / 2.0);
    let (left, right) = (near.left() - gap - half.x, near.right() + gap + half.x);
    let (top, bottom) = (near.top() - gap - half.y, near.bottom() + gap + half.y);
    let around = [pos2(c.x, bottom), pos2(c.x, top), pos2(right, c.y), pos2(left, c.y), pos2(right, bottom), pos2(right, top), pos2(left, top), pos2(left, bottom), c, pos2(c.x, c.y + 2.0 * size.y)];
    let room = Rect::from_min_max(area.min + half, (area.max - half).max(area.min + half));
    let cover = |r: Rect| taken.iter().map(|t| t.intersect(r)).filter(|i| i.is_positive()).map(|i| i.area()).sum::<f32>();
    let bands = around.map(|at| Rect::from_center_size(room.clamp(at), size));
    // The first of the least covered.
    bands.into_iter().fold(None, |best: Option<(f32, Rect)>, r| match best {
        Some((least, _)) if cover(r) >= least => best,
        _ => Some((cover(r), r)),
    })
    .map_or(near, |b| b.1)
}

#[cfg(test)]
mod tests {
    use super::super::Surface as Place;
    use super::*;
    use crate::sync;
    use egui::Event;
    use projekt_graph::{Command, Graph};

    const SIZE: (u32, u32) = (1600, 800);

    fn image() -> Rect {
        Rect::from_min_size(pos2(100.0, 50.0), vec2(800.0, 400.0))
    }

    /// The mode on the viewer, played with real pointer and key events.
    struct Bench {
        ctx: egui::Context,
        m: Mapping,
        h: History,
        node: NodeId,
        time: f64,
        modifiers: Modifiers,
    }

    impl Bench {
        fn new(surfaces: &[Surface]) -> Self {
            let mut h = History::new(Graph::new());
            let mut add = |kind: &str| sync::apply(&mut h, Command::AddNode { kind: kind.into(), position: [0.0, 0.0], name: None }, None).unwrap().unwrap();
            let (node, output) = (add("texture.surfaces"), add("output.screen"));
            sync::apply(&mut h, Command::Connect { from: (node, "output".into()), to: (output, "input".into()) }, None).unwrap();
            write(&mut h, node, surfaces, None).unwrap();
            let mut m = Mapping::default();
            m.start(h.graph(), output, &[node], Place::Viewer);
            let mut b = Self { ctx: egui::Context::default(), m, h, node, time: 0.0, modifiers: Modifiers::NONE };
            b.frame(vec![]);
            b.frame(vec![]);
            b
        }

        fn frame(&mut self, mut events: Vec<Event>) {
            self.time += 0.05;
            events.insert(0, Event::ModifiersChanged(self.modifiers));
            let area = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 500.0));
            let input = egui::RawInput { screen_rect: Some(area), time: Some(self.time), events, ..Default::default() };
            let (m, h) = (&mut self.m, &mut self.h);
            let mut out = self.ctx.run_ui(input, |ui| {
                let out = m.show(ui, area, image(), SIZE, h, true);
                assert!(out.errors.is_empty(), "{:?}", out.errors);
            });
            out.textures_delta.clear();
        }

        fn button(&mut self, pos: Pos2, button: PointerButton, pressed: bool) {
            let modifiers = self.modifiers;
            self.frame(vec![Event::PointerMoved(pos), Event::PointerButton { pos, button, pressed, modifiers }]);
        }

        /// Far enough in time from the previous one not to be a double click.
        fn click(&mut self, at: [f32; 2]) {
            self.time += 1.0;
            self.quick_click(at);
        }

        fn quick_click(&mut self, at: [f32; 2]) {
            let p = to_screen(image(), at);
            self.button(p, PointerButton::Primary, true);
            self.button(p, PointerButton::Primary, false);
        }

        fn drag(&mut self, from: Pos2, to: Pos2) {
            self.time += 1.0;
            self.button(from, PointerButton::Primary, true);
            for k in 1..=3 {
                self.frame(vec![Event::PointerMoved(from + (to - from) * (k as f32 / 3.0))]);
            }
            self.button(to, PointerButton::Primary, false);
        }

        fn key(&mut self, key: Key) {
            let modifiers = self.modifiers;
            self.frame(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }]);
            self.frame(vec![Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers }]);
        }

        fn list(&self) -> Vec<Surface> {
            read(self.h.graph(), self.node).unwrap()
        }

        fn active(&self) -> Option<u32> {
            self.m.surfaces.active
        }
    }

    fn quad(id: u32, x0: f32, y0: f32, x1: f32, y1: f32) -> Surface {
        Surface { id, points: vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]], ..Default::default() }
    }

    fn three() -> Vec<Surface> {
        vec![quad(1, 0.05, 0.1, 0.65, 0.9), quad(2, 0.15, 0.2, 0.6, 0.8), quad(3, 0.7, 0.2, 0.9, 0.6)]
    }

    #[test]
    fn clicks_go_down_the_stack_only_at_the_same_place() {
        let mut b = Bench::new(&three());
        // On entry, the top surface is active.
        assert_eq!(b.active(), Some(3));
        b.click([0.4, 0.4]);
        assert_eq!(b.active(), Some(2));
        b.click([0.4, 0.4]);
        assert_eq!(b.active(), Some(1));
        b.click([0.4, 0.4]);
        assert_eq!(b.active(), Some(2));
        b.click([0.4, 0.4]);
        // Elsewhere on both: the top one.
        b.click([0.3, 0.6]);
        assert_eq!(b.active(), Some(2));
        // Beside every surface: none.
        b.click([0.95, 0.95]);
        assert_eq!(b.active(), None);
        assert_eq!(b.list(), three(), "a click never writes");
    }

    #[test]
    fn a_press_on_another_surface_drags_it_at_once() {
        let mut b = Bench::new(&three());
        let from = to_screen(image(), [0.4, 0.4]);
        b.drag(from, from + vec2(40.0, 30.0));
        assert_eq!(b.active(), Some(2));
        let list = b.list();
        assert!((list[1].points[0][0] - 0.2).abs() < 1e-5 && (list[1].points[0][1] - 0.275).abs() < 1e-5, "{:?}", list[1].points);
        assert_eq!((&list[0], &list[2]), (&three()[0], &three()[2]));
        b.h.undo().unwrap();
        assert_eq!(b.list(), three());
    }

    #[test]
    fn a_dragged_corner_snaps_unless_ctrl_is_held() {
        // The top left corner of 3 comes next to the top right corner of 2.
        let near = to_screen(image(), [0.6, 0.2]) + vec2(4.0, -5.0);
        let mut b = Bench::new(&three());
        b.drag(to_screen(image(), [0.7, 0.2]), near);
        let list = b.list();
        assert_eq!(list[2].points[0], list[1].points[1]);
        assert_eq!(list[2].points[1..], three()[2].points[1..]);
        assert!(b.m.surfaces.guides.is_empty(), "the guide goes with the gesture");
        for off in [false, true] {
            let mut b = Bench::new(&three());
            if off {
                b.key(Key::S);
            } else {
                b.modifiers = Modifiers::COMMAND;
            }
            b.drag(to_screen(image(), [0.7, 0.2]), near);
            let p = to_screen(image(), b.list()[2].points[0]);
            assert!(p.distance(near) < 1e-2, "{p:?}");
        }
    }

    #[test]
    fn a_locked_surface_is_chosen_but_does_not_move() {
        let mut list = three();
        list[1].locked = true;
        let mut b = Bench::new(&list);
        let from = to_screen(image(), [0.4, 0.4]);
        b.drag(from, from + vec2(40.0, 30.0));
        assert_eq!(b.active(), Some(2));
        b.key(Key::ArrowRight);
        b.key(Key::Delete);
        // Its corner either.
        let corner = to_screen(image(), [0.15, 0.2]);
        b.drag(corner, corner + vec2(-30.0, 10.0));
        assert_eq!(b.list(), list);
        b.key(Key::L);
        b.key(Key::ArrowRight);
        assert_ne!(b.list()[1].points, list[1].points);
    }

    #[test]
    fn arrows_move_the_surface_or_its_chosen_points_by_one_pixel() {
        let mut b = Bench::new(&three());
        b.key(Key::ArrowRight);
        b.key(Key::ArrowRight);
        let moved = b.list()[2].points.clone();
        assert!(moved.iter().zip(&three()[2].points).all(|(a, z)| (a[0] - z[0] - 2.0 / 1600.0).abs() < 1e-6 && a[1] == z[1]));
        // One burst, one step.
        b.h.undo().unwrap();
        assert_eq!(b.list(), three());
        b.click([0.7, 0.2]);
        b.modifiers = Modifiers::SHIFT;
        b.click([0.9, 0.2]);
        b.key(Key::ArrowDown);
        let p = b.list()[2].points.clone();
        assert!((p[0][1] - 0.2 - 0.1 / 800.0).abs() < 1e-6 && p[1][1] == p[0][1]);
        assert_eq!(p[2..], three()[2].points[2..]);
    }

    #[test]
    fn a_shift_rectangle_selects_points_from_inside_a_surface() {
        let mut b = Bench::new(&three());
        b.modifiers = Modifiers::SHIFT;
        b.drag(to_screen(image(), [0.8, 0.4]), to_screen(image(), [0.95, 0.7]));
        assert_eq!(b.m.surfaces.points, BTreeSet::from([2]));
        assert_eq!(b.list(), three());
    }

    #[test]
    fn a_double_click_on_the_edge_of_a_polygon_adds_a_corner() {
        let mut s = quad(1, 0.2, 0.2, 0.6, 0.6);
        s.shape = Shape::Polygon;
        let mut b = Bench::new(&[s, quad(2, 0.7, 0.1, 0.9, 0.3)]);
        b.click([0.3, 0.5]);
        b.click([0.3, 0.2]);
        b.quick_click([0.3, 0.2]);
        let p = b.list()[0].points.clone();
        assert_eq!(p.len(), 5);
        assert!((p[1][0] - 0.3).abs() < 1e-4 && (p[1][1] - 0.2).abs() < 1e-6, "{p:?}");
    }

    #[test]
    fn the_right_click_chooses_the_surface_and_its_menu_acts_on_it() {
        let mut b = Bench::new(&three());
        let p = to_screen(image(), [0.4, 0.4]);
        b.button(p, PointerButton::Secondary, true);
        b.button(p, PointerButton::Secondary, false);
        assert_eq!(b.active(), Some(2));
        assert!(Popup::is_any_open(&b.ctx));
        // Escape closes the menu, not the mode; a click beside it only closes it.
        b.click([0.05, 0.98]);
        assert_eq!(b.active(), Some(2));
        assert!(!Popup::is_any_open(&b.ctx));
    }

    #[test]
    fn handles_of_a_surface_as_large_as_the_output_stay_in_the_window() {
        let window = Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0));
        let s = quad(1, 0.0, 0.0, 1.0, 1.0);
        let k = Handles::new(&s, window, window);
        for q in k.points.iter().chain([&k.rotate, &k.scale]) {
            assert!(window.shrink(k.radius).contains(*q), "{q:?}");
        }
        assert_eq!(k.hit(&s, window, k.points[2]), Some(Hit::Point(2)));
        // A dense grid: its handles never touch.
        let dense = Surface { shape: Shape::Grid, cols: 17, rows: 17, points: projekt_graph::regular_grid(17, 17), ..Default::default() };
        let image = Rect::from_min_size(Pos2::ZERO, vec2(480.0, 270.0));
        assert!(2.0 * Handles::new(&dense, image, image).radius < 270.0 / 16.0);
    }

    #[test]
    fn tab_with_a_single_target_keeps_the_active_surface() {
        let mut b = Bench::new(&three());
        b.click([0.4, 0.4]);
        b.key(Key::Tab);
        assert_eq!(b.active(), Some(2));
    }

    #[test]
    fn the_chosen_surface_is_the_same_in_the_panel_and_on_the_handles() {
        let mut b = Bench::new(&three());
        let list = b.list();
        let node = b.node;
        // A click on the image chooses in the panel.
        b.click([0.4, 0.4]);
        assert_eq!(b.m.chosen_surface(node, &list), Some(2));
        // The panel chooses the handles, which the arrows then move.
        b.m.choose_surface(node, Some(1));
        b.key(Key::ArrowRight);
        assert_eq!(b.active(), Some(1));
        assert_ne!(b.list()[0].points, list[0].points);
        assert_eq!(b.list()[1], list[1]);
        // Kept when the mode ends, and taken back on the next use instead of the top surface.
        let output = b.m.active_output().unwrap();
        b.m.stop();
        assert_eq!(b.m.chosen_surface(node, &list), Some(1));
        b.m.start(b.h.graph(), output, &[node], Place::Viewer);
        b.frame(vec![]);
        assert_eq!(b.active(), Some(1));
        // Deselected on the image: nothing chosen in the panel either.
        b.click([0.95, 0.95]);
        assert_eq!(b.m.chosen_surface(node, &list), None);
    }

    #[test]
    fn delete_with_selected_corners_removes_a_surface_that_is_not_a_polygon() {
        for shape in [Shape::Quad, Shape::Triangle, Shape::Ellipse, Shape::Grid] {
            let mut s = quad(1, 0.2, 0.2, 0.6, 0.6);
            s.shape = shape;
            if shape == Shape::Triangle {
                s.points.pop();
            }
            if shape == Shape::Grid {
                (s.cols, s.rows, s.points) = (3, 3, projekt_graph::regular_grid(3, 3));
            }
            for locked in [true, false] {
                s.locked = locked;
                let before = vec![quad(2, 0.7, 0.1, 0.9, 0.3), s.clone()];
                let mut b = Bench::new(&before);
                b.m.surfaces.points = BTreeSet::from([0, 1]);
                b.key(Key::Delete);
                if locked {
                    assert_eq!(b.list(), before, "{shape:?}");
                    continue;
                }
                assert_eq!(b.list(), before[..1], "{shape:?}");
                // One step, and a second press takes nothing else.
                b.key(Key::Delete);
                assert_eq!((b.list(), b.active()), (before[..1].to_vec(), None), "{shape:?}");
                b.h.undo().unwrap();
                assert_eq!(b.list(), before, "{shape:?}");
            }
        }
    }

    #[test]
    fn nothing_is_chosen_after_a_removal_from_the_panel() {
        for editing in [true, false] {
            let mut b = Bench::new(&three());
            let node = b.node;
            if !editing {
                b.m.stop();
            }
            b.m.run_on_surface(&mut b.h, node, &three(), Action::Remove).unwrap();
            let list = b.list();
            assert_eq!((list.len(), b.m.chosen_surface(node, &list)), (2, None), "{editing}");
            if editing {
                b.frame(vec![]);
                b.key(Key::Delete);
                assert_eq!((b.list(), b.active()), (list.clone(), None));
            }
            b.m.run_on_surface(&mut b.h, node, &list, Action::Remove).unwrap();
            assert_eq!(b.list(), list, "{editing}");
        }
    }

    #[test]
    fn the_selection_after_an_undo() {
        for editing in [true, false] {
            for (action, after, undone) in [
                // The removed surface comes back, not chosen.
                (Action::Remove, None, None),
                // The added one goes: no other one takes its place.
                (Action::Add(Shape::Quad, None), Some(4), None),
                // The chosen one stays chosen whatever its place.
                (Action::ToBottom, Some(3), Some(3)),
            ] {
                let mut b = Bench::new(&three());
                let node = b.node;
                if !editing {
                    b.m.stop();
                }
                b.m.run_on_surface(&mut b.h, node, &three(), action).unwrap();
                if editing {
                    b.frame(vec![]);
                }
                assert_eq!(b.m.chosen_surface(node, &b.list()), after, "{editing} {action:?}");
                b.h.undo().unwrap();
                if editing {
                    b.frame(vec![]);
                }
                assert_eq!(b.list(), three());
                assert_eq!(b.m.chosen_surface(node, &three()), undone, "{editing} {action:?}");
            }
        }
    }

    #[test]
    fn the_buttons_over_the_output_window_leave_the_surface_alone() {
        let mut b = Bench::new(&three());
        let output = b.m.active_output().unwrap();
        b.m.stop();
        b.m.start(b.h.graph(), output, &[b.node], Place::Output);
        b.frame(vec![]);
        b.frame(vec![]);
        let bar = b.m.controls.rect;
        assert!(bar.is_positive());
        let mut menus = 0;
        // "Snapping" at the left of the controls, "Surface" at their right, then their margin.
        for at in [pos2(bar.left() + theme::SPACE_XL, bar.center().y), pos2(bar.right() - theme::SPACE_XL, bar.center().y), bar.left_top() + Vec2::splat(1.0)] {
            b.m.surfaces.activate(Some(2));
            b.time += 1.0;
            b.button(at, PointerButton::Primary, true);
            assert!(b.m.frame.is_none() && b.m.surfaces.gesture.is_none(), "{at:?}");
            b.button(at, PointerButton::Primary, false);
            assert_eq!(b.active(), Some(2), "{at:?}");
            // Closes the menu of "Surface", opened by the second click.
            if Popup::is_any_open(&b.ctx) {
                menus += 1;
                b.key(Key::Escape);
            }
        }
        assert_eq!(menus, 1);
        assert!(b.m.surfaces.snap_off, "the first click was on the snapping button");
        assert_eq!(b.list(), three());
    }

    #[test]
    fn a_tag_avoids_what_is_already_there() {
        let area = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0));
        let near = Rect::from_center_size(pos2(200.0, 150.0), Vec2::splat(40.0));
        let below = Rect::from_min_size(pos2(100.0, 175.0), vec2(200.0, 60.0));
        let r = place(area, near, &[near, below], vec2(80.0, 20.0));
        assert!(!r.intersects(below) && !r.intersects(near) && area.contains_rect(r), "{r:?}");
    }

    #[test]
    fn coordinates_are_in_output_pixels() {
        assert_eq!(pixels(0.5, 1920), "960.0");
        assert_eq!(pixels(-0.000_01, 1920), "0.0");
        assert_eq!(pixels(-0.1, 1000), "-100.0");
    }
}
