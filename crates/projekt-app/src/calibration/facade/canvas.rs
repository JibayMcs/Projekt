//! The photo in the window: zoom, drawing, selection and correction of the shapes, and the points
//! matched between two photos.

use std::collections::BTreeSet;

use egui::{Align2, Color32, CursorIcon, FontId, Painter, PointerButton, Pos2, Rect, Response, Sense, Shape as Paint, Ui, Vec2, pos2, vec2};
use projekt_graph::NodeId;
use projekt_graph::surfaces::{Shape, Surface, apply, unit_square_to_quad};
use projekt_i18n::t;

use super::Sheet;
use super::convert::{Point, Spot};
use super::drafts::{Draft, Drafts, Status};
use crate::theme;

const MAX_ZOOM: f32 = 16.0;
/// Reach of the pointer around a corner.
const REACH: f32 = theme::SPACE_L;
/// Smallest side of a shape drawn by dragging, in points of the screen.
const MIN_DRAWN: f32 = theme::SPACE_M;
const DASH: f32 = theme::SPACE_S;

/// Part of the photo shown.
#[derive(Debug, Clone, Copy)]
pub struct View {
    zoom: f32,
    /// Place of the photo (parts of its size) at the middle of the area.
    center: Vec2,
}

impl Default for View {
    fn default() -> Self {
        Self { zoom: 1.0, center: vec2(0.5, 0.5) }
    }
}

/// The photo as it is on the screen.
#[derive(Clone, Copy)]
struct Shown {
    area: Rect,
    image: Rect,
    photo: Vec2,
}

impl Shown {
    fn screen(&self, p: Point) -> Pos2 {
        self.image.min + self.image.size() * vec2(p[0] as f32, p[1] as f32) / self.photo
    }

    fn photo(&self, p: Pos2) -> Point {
        let at = (p - self.image.min) / self.image.size() * self.photo;
        [f64::from(at.x.clamp(0.0, self.photo.x)), f64::from(at.y.clamp(0.0, self.photo.y))]
    }
}

impl View {
    /// The wheel zooms around the pointer; the middle and right buttons move the photo.
    fn show(&mut self, ui: &Ui, response: &Response, sheet: &Sheet, covered: bool) -> (Shown, Painter) {
        let area = response.rect;
        let size = &sheet.measurement.photo;
        let photo = vec2(size.width as f32, size.height as f32);
        let whole = theme::fit_ratio(area, photo.x / photo.y).size();
        if let Some(pointer) = response.hover_pos() {
            let (wheel, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let zoom = (self.zoom * pinch * if pinch == 1.0 { (wheel * 0.005).exp() } else { 1.0 }).clamp(1.0, MAX_ZOOM);
            let away = (pointer - area.center()) / whole;
            self.center += away / self.zoom - away / zoom;
            self.zoom = zoom;
        }
        if response.dragged_by(PointerButton::Middle) || response.dragged_by(PointerButton::Secondary) {
            self.center -= response.drag_delta() / (whole * self.zoom);
        }
        // No more empty room than at the start.
        let keep = |c: f32, area: f32, image: f32| {
            let half = (area / image / 2.0).min(0.5);
            c.clamp(half, 1.0 - half)
        };
        let shown = whole * self.zoom;
        self.center = vec2(keep(self.center.x, area.width(), shown.x), keep(self.center.y, area.height(), shown.y));
        let image = Rect::from_min_size(area.center() - self.center * shown, shown);
        let painter = ui.painter_at(area);
        painter.rect_filled(area, theme::RADIUS_SMALL, theme::LETTERBOX);
        let all = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(sheet.photo.id(), image, all, Color32::WHITE);
        if covered {
            painter.image(sheet.area.id(), image, all, Color32::WHITE);
        }
        (Shown { area, image, photo }, painter)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    /// Select, move, correct the corners.
    #[default]
    Correct,
    Draw,
}

enum Gesture {
    Corner { key: u64, index: usize, offset: Vec2 },
    Move { last: Pos2 },
    Select { start: Pos2 },
    Rectangle { start: Pos2 },
}

#[derive(Default)]
pub struct Canvas {
    pub view: View,
    pub tool: Tool,
    gesture: Option<Gesture>,
    /// Corners already clicked of a shape being drawn.
    pub clicks: Vec<Point>,
}

/// The destination, as it is in the graph now.
#[derive(Clone, Copy)]
pub struct Destination<'a> {
    pub node: Option<NodeId>,
    pub surfaces: &'a [Surface],
}

pub fn status_color(status: Status) -> Color32 {
    match status {
        Status::Proposed => theme::WARNING,
        Status::Ready | Status::Corrected => theme::OK,
        Status::Written => theme::ACCENT,
    }
}

impl Canvas {
    pub fn edit(&mut self, ui: &mut Ui, size: Vec2, sheet: &Sheet, covered: bool, drafts: &mut Drafts, to: Destination) {
        let (_, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let (shown, painter) = self.view.show(ui, &response, sheet, covered);
        self.point(ui, &response, shown, drafts, to);
        for selected in [false, true] {
            for d in drafts.list.iter().filter(|d| drafts.selected.contains(&d.key) == selected) {
                paint_draft(&painter, shown, d, selected, status_color(d.status(to.node, to.surfaces)));
            }
        }
        self.paint_gesture(&painter, &response, shown);
    }

    fn point(&mut self, ui: &Ui, response: &Response, shown: Shown, drafts: &mut Drafts, to: Destination) {
        let pointer = response.interact_pointer_pos().or(response.hover_pos());
        let adding = ui.input(|i| i.modifiers.shift || i.modifiers.command);
        if self.tool == Tool::Draw {
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            }
            if response.drag_started_by(PointerButton::Primary)
                && let Some(start) = ui.input(|i| i.pointer.press_origin())
            {
                self.clicks.clear();
                self.gesture = Some(Gesture::Rectangle { start });
            }
            if response.clicked()
                && let Some(p) = pointer
            {
                self.clicks.push(shown.photo(p));
                if let Ok(corners) = <[Point; 4]>::try_from(self.clicks.as_slice()) {
                    self.clicks.clear();
                    drafts.draw(corners, to.surfaces);
                }
            }
        } else {
            let hit = pointer.and_then(|p| corner_at(drafts, shown, p));
            let under = pointer.and_then(|p| draft_at(drafts, shown, p));
            if response.hovered() && self.gesture.is_none() {
                match (hit, under) {
                    (Some(_), _) => ui.ctx().set_cursor_icon(CursorIcon::Grab),
                    (None, Some(_)) => ui.ctx().set_cursor_icon(CursorIcon::PointingHand),
                    _ => {}
                }
            }
            if response.clicked() {
                match under {
                    Some(key) if adding => {
                        if !drafts.selected.remove(&key) {
                            drafts.selected.insert(key);
                        }
                    }
                    Some(key) => drafts.selected = [key].into(),
                    None if hit.is_none() && !adding => drafts.selected.clear(),
                    None => {}
                }
            }
            if response.drag_started_by(PointerButton::Primary)
                && let Some(start) = ui.input(|i| i.pointer.press_origin())
            {
                self.gesture = Some(if let Some((key, index)) = corner_at(drafts, shown, start) {
                    let corner = drafts.get(key).map_or(start, |d| shown.screen(d.figure.points[index]));
                    Gesture::Corner { key, index, offset: corner - start }
                } else if let Some(key) = draft_at(drafts, shown, start).filter(|_| !adding) {
                    if !drafts.selected.contains(&key) {
                        drafts.selected = [key].into();
                    }
                    Gesture::Move { last: start }
                } else {
                    Gesture::Select { start }
                });
            }
        }
        let Some(pointer) = response.interact_pointer_pos().filter(|_| self.gesture.is_some()) else {
            if !response.dragged() {
                self.gesture = None;
            }
            return;
        };
        match &mut self.gesture {
            Some(Gesture::Corner { key, index, offset }) => {
                let to = shown.photo(pointer + *offset);
                if let Some(d) = drafts.get_mut(*key)
                    && d.figure.points[*index] != to
                {
                    d.figure.points[*index] = to;
                    d.touch();
                }
            }
            Some(Gesture::Move { last }) => {
                let (from, to) = (shown.photo(*last), shown.photo(pointer));
                let delta = [to[0] - from[0], to[1] - from[1]];
                let limits = [f64::from(shown.photo.x), f64::from(shown.photo.y)];
                let keys = drafts.selected.clone();
                // All together, or not at all: the shapes keep their size at the border.
                let stays = |d: &Draft| d.figure.points.iter().all(|p| (0..2).all(|k| (0.0..=limits[k]).contains(&(p[k] + delta[k]))));
                if delta != [0.0; 2] && drafts.list.iter().filter(|d| keys.contains(&d.key)).all(stays) {
                    for d in drafts.list.iter_mut().filter(|d| keys.contains(&d.key)) {
                        d.figure.points.iter_mut().for_each(|p| *p = [p[0] + delta[0], p[1] + delta[1]]);
                        d.touch();
                    }
                    *last = pointer;
                }
            }
            _ => {}
        }
        if response.drag_stopped() {
            match self.gesture.take() {
                Some(Gesture::Rectangle { start }) => {
                    let r = Rect::from_two_pos(start, pointer);
                    if r.width() >= MIN_DRAWN && r.height() >= MIN_DRAWN {
                        drafts.draw([r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].map(|p| shown.photo(p)), to.surfaces);
                    }
                }
                Some(Gesture::Select { start }) => {
                    let r = Rect::from_two_pos(start, pointer);
                    let inside: BTreeSet<u64> = (drafts.list.iter())
                        .filter(|d| d.figure.outline().iter().all(|p| r.contains(shown.screen(*p))))
                        .map(|d| d.key)
                        .collect();
                    if !adding {
                        drafts.selected.clear();
                    }
                    drafts.selected.extend(inside);
                }
                _ => {}
            }
        }
    }

    fn paint_gesture(&self, painter: &Painter, response: &Response, shown: Shown) {
        let stroke = theme::stroke(theme::STROKE_ACCENT, theme::ACCENT);
        let pointer = response.interact_pointer_pos().or(response.hover_pos());
        if let (Some(Gesture::Rectangle { start } | Gesture::Select { start }), Some(p)) = (&self.gesture, pointer) {
            painter.rect(Rect::from_two_pos(*start, p), 0.0, theme::ACCENT.gamma_multiply(0.12), stroke, egui::StrokeKind::Middle);
        }
        let mut line: Vec<Pos2> = self.clicks.iter().map(|p| shown.screen(*p)).collect();
        for p in &line {
            painter.circle_filled(*p, theme::HANDLE_RADIUS, theme::ACCENT);
        }
        if !line.is_empty() {
            line.extend(pointer);
            painter.add(Paint::line(line, stroke));
        }
    }
}

/// Corner of a selected shape under the pointer.
fn corner_at(drafts: &Drafts, shown: Shown, p: Pos2) -> Option<(u64, usize)> {
    let selected = drafts.list.iter().filter(|d| drafts.selected.contains(&d.key));
    selected
        .flat_map(|d| d.figure.points.iter().enumerate().map(|(i, c)| (shown.screen(*c).distance(p), d.key, i)))
        .filter(|(distance, _, _)| *distance <= REACH)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, key, i)| (key, i))
}

/// The smallest shape under the pointer, so that a window is reached inside a larger panel.
fn draft_at(drafts: &Drafts, shown: Shown, p: Pos2) -> Option<u64> {
    let extent = |d: &Draft| Rect::from_points(&d.figure.outline().iter().map(|p| shown.screen(*p)).collect::<Vec<_>>()).area();
    let inside = |d: &&Draft| {
        let o: Vec<Pos2> = d.figure.outline().iter().map(|p| shown.screen(*p)).collect();
        let crossed = |(i, a): &(usize, &Pos2)| {
            let b = o[(i + 1) % o.len()];
            (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
        };
        o.iter().enumerate().filter(crossed).count() % 2 == 1
    };
    drafts.list.iter().filter(inside).min_by(|a, b| extent(a).total_cmp(&extent(b))).map(|d| d.key)
}

fn paint_draft(painter: &Painter, shown: Shown, d: &Draft, selected: bool, color: Color32) {
    let converted = d.converted();
    let color = if d.kept && converted.is_some_and(|c| !c.complete()) { theme::ERROR } else { color };
    let mut outline: Vec<Pos2> = d.figure.outline().iter().map(|p| shown.screen(*p)).collect();
    let Some(first) = outline.first().copied() else { return };
    let bounds = Rect::from_points(&outline);
    if d.figure.shape == Shape::Ellipse
        && let Some(m) = square_on(&d.figure.points)
    {
        outline = (0..48).map(|i| (f64::from(i) / 48.0 * std::f64::consts::TAU).sin_cos()).map(|(s, c)| shown.screen(apply(&m, [0.5 + c / 2.0, 0.5 + s / 2.0]))).collect();
    }
    outline.push(outline.first().copied().unwrap_or(first));
    let width = if selected { theme::STROKE_STRONG } else { theme::STROKE_ACCENT };
    painter.add(Paint::line(outline.clone(), theme::stroke(width + 2.0 * theme::STROKE, Color32::from_black_alpha(160))));
    if d.kept {
        painter.add(Paint::line(outline, theme::stroke(width, color)));
    } else {
        painter.extend(Paint::dashed_line(&outline, theme::stroke(width, color), DASH, DASH));
    }
    // The grid that will be made, seen on the photo.
    if d.is_grid()
        && let (Some(fit), Some(m)) = (converted.and_then(|c| c.grid.as_ref()), square_on(&d.figure.points))
    {
        let stroke = theme::stroke(theme::STROKE, color.gamma_multiply(0.7));
        for i in 1..fit.side - 1 {
            let t = i as f64 / (fit.side - 1) as f64;
            for ends in [[[t, 0.0], [t, 1.0]], [[0.0, t], [1.0, t]]] {
                painter.line_segment(ends.map(|p| shown.screen(apply(&m, p))), stroke);
            }
        }
    }
    let radius = if d.figure.points.len() > 9 { theme::HANDLE_RADIUS * 0.6 } else { theme::HANDLE_RADIUS };
    for (i, p) in d.figure.points.iter().enumerate() {
        let at = shown.screen(*p);
        let spot = converted.and_then(|c| c.spots.get(i));
        if selected {
            painter.circle(at, radius, theme::TEXT_HEADER, theme::stroke(theme::HANDLE_HALO, Color32::BLACK));
            painter.circle_stroke(at, radius, theme::stroke(theme::STROKE, color));
        }
        match spot {
            Some(Spot::Missing(_)) => {
                let arm = theme::SPACE_M;
                for (w, c) in [(theme::STROKE_STRONG + 2.0 * theme::STROKE, Color32::BLACK), (theme::STROKE_STRONG, theme::ERROR)] {
                    painter.line_segment([at - vec2(arm, arm), at + vec2(arm, arm)], theme::stroke(w, c));
                    painter.line_segment([at - vec2(arm, -arm), at + vec2(arm, -arm)], theme::stroke(w, c));
                }
            }
            Some(Spot::Deduced(_)) if selected => {
                painter.circle_stroke(at, radius + theme::HANDLE_RING_GAP, theme::stroke(theme::STROKE_ACCENT, theme::WARNING));
            }
            _ => {}
        }
    }
    // The name, where it fits.
    if d.name.is_empty() {
        return;
    }
    let text = painter.layout_no_wrap(d.name.clone(), FontId::proportional(theme::TEXT_SMALL), theme::TEXT_HEADER);
    let band = Align2::CENTER_CENTER.anchor_size(bounds.center(), text.size() + vec2(theme::SPACE_M, theme::SPACE_XS));
    if (selected || band.width() < bounds.width()) && band.height() < bounds.height() && shown.area.contains_rect(band) {
        painter.rect_filled(band, theme::RADIUS_SMALL, theme::OVERLAY);
        painter.galley(band.center() - text.size() / 2.0, text, theme::TEXT_HEADER);
    }
}

fn square_on(points: &[Point]) -> Option<projekt_graph::surfaces::Homography> {
    unit_square_to_quad(<[Point; 4]>::try_from(points).ok()?.map(|p| p.map(|c| c as f32)))
}

/// Points matched between two photos, four on each.
#[derive(Default)]
pub struct Picker {
    view: View,
    pub points: Vec<Point>,
    moving: Option<usize>,
}

impl Picker {
    pub fn show(&mut self, ui: &mut Ui, size: Vec2, sheet: &Sheet, title: &str) {
        let (_, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let (shown, painter) = self.view.show(ui, &response, sheet, false);
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        if response.drag_started_by(PointerButton::Primary)
            && let Some(start) = ui.input(|i| i.pointer.press_origin())
        {
            self.moving = self.points.iter().position(|p| shown.screen(*p).distance(start) <= REACH);
        }
        if let Some(p) = response.interact_pointer_pos() {
            if let Some(i) = self.moving.filter(|i| *i < self.points.len()) {
                self.points[i] = shown.photo(p);
            } else if response.clicked() && self.points.len() < 4 {
                self.points.push(shown.photo(p));
            }
        }
        if response.drag_stopped() || !response.dragged() {
            self.moving = None;
        }
        for (i, p) in self.points.iter().enumerate() {
            let (at, arm) = (shown.screen(*p), theme::SPACE_L);
            for (w, c) in [(theme::STROKE_STRONG + 2.0 * theme::STROKE, Color32::BLACK), (theme::STROKE_ACCENT, theme::ACCENT)] {
                painter.line_segment([at - vec2(arm, 0.0), at + vec2(arm, 0.0)], theme::stroke(w, c));
                painter.line_segment([at - vec2(0.0, arm), at + vec2(0.0, arm)], theme::stroke(w, c));
            }
            let text = painter.layout_no_wrap((i + 1).to_string(), FontId::proportional(theme::TEXT_HEADING), theme::TEXT_HEADER);
            let band = Rect::from_min_size(at + vec2(theme::SPACE_XS, theme::SPACE_XS), text.size() + vec2(theme::SPACE_XS, 0.0));
            painter.rect_filled(band, theme::RADIUS_SMALL, theme::OVERLAY);
            painter.galley(band.min + vec2(theme::SPACE_2XS, 0.0), text, theme::TEXT_HEADER);
        }
        let next = if self.points.len() < 4 { t!("facade.realign.next_point", n = self.points.len() + 1) } else { t!("facade.realign.points_done") };
        theme::paint_overlay(&painter, shown.area.min + vec2(theme::SPACE_M, theme::SPACE_M), shown.area.width() - 2.0 * theme::SPACE_M, &[(format!("{title} - {next}"), theme::TEXT_HEADER)]);
    }
}
