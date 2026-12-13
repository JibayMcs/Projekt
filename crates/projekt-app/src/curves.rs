//! History of the channels of Channels nodes, for the small scrolling curves of the editor.

use std::collections::{HashMap, VecDeque};

use egui::{Align2, Color32, Pos2, Rect, Stroke, Vec2, pos2, vec2};
use projekt_graph::NodeId;

use crate::theme;

/// Duration of the history kept (seconds).
pub const WINDOW: f32 = 5.0;
/// Safeguard: points kept per channel.
const MAX_POINTS: usize = 1200;

/// Series of a channel: (time, value).
type Series = VecDeque<(f32, f32)>;

#[derive(Default)]
pub struct ChannelHistory {
    nodes: HashMap<NodeId, Vec<(String, Series)>>,
}

impl ChannelHistory {
    /// Adds a node's current values at time `t` and forgets what falls outside the window.
    /// Channels that disappear or change name are removed.
    pub fn save(&mut self, node: NodeId, t: f32, channels: &[(String, f32)]) {
        if channels.is_empty() {
            self.nodes.remove(&node);
            return;
        }
        let series = self.nodes.entry(node).or_default();
        series.retain(|(name, _)| channels.iter().any(|(n, _)| n == name));
        for (name, v) in channels {
            if !v.is_finite() {
                continue;
            }
            let i = match series.iter().position(|(n, _)| n == name) {
                Some(i) => i,
                None => {
                    series.push((name.clone(), Series::new()));
                    series.len() - 1
                }
            };
            let s = &mut series[i].1;
            // Time went backwards (new engine): start over from zero.
            if s.back().is_some_and(|(dt, _)| *dt > t) {
                s.clear();
            }
            s.push_back((t, *v));
            while s.front().is_some_and(|(dt, _)| t - *dt > WINDOW) || s.len() > MAX_POINTS {
                s.pop_front();
            }
        }
    }

    /// Forgets nodes that are no longer part of the graph.
    pub fn keep(&mut self, exists: impl Fn(NodeId) -> bool) {
        self.nodes.retain(|n, _| exists(*n));
    }

    pub fn series(&self, node: NodeId) -> &[(String, Series)] {
        self.nodes.get(&node).map_or(&[], Vec::as_slice)
    }
}

/// Channel colors (one per series, cycling).
const COLORS: [Color32; 6] = [
    Color32::from_rgb(98, 214, 132),
    Color32::from_rgb(244, 176, 68),
    Color32::from_rgb(112, 172, 250),
    Color32::from_rgb(244, 104, 146),
    Color32::from_rgb(196, 138, 244),
    Color32::from_rgb(122, 224, 224),
];

/// Channels listed in a node's legend (the others are summarized as "+ N").
const LEGEND_MAX: usize = 12;

/// Bounds shared by all series (slightly widened; ±1 if everything is flat).
pub fn bounds(series: &[(String, Series)]) -> (f32, f32) {
    let (mut min, mut max) = (f32::MAX, f32::MIN);
    for (_, s) in series {
        for (_, v) in s {
            min = min.min(*v);
            max = max.max(*v);
        }
    }
    if min > max {
        return (-1.0, 1.0);
    }
    if max - min < 1e-4 {
        return (min - 1.0, max + 1.0);
    }
    let margin = (max - min) * 0.08;
    (min - margin, max + margin)
}

/// Appends a point to a polyline, a flat run being kept as its two ends.
fn extend(points: &mut Vec<(f32, f32)>, p: (f32, f32)) {
    match points.as_mut_slice() {
        [.., a, b] if a.1 == p.1 && b.1 == p.1 => *b = p,
        [.., b] if *b == p => {}
        _ => points.push(p),
    }
}

/// Points of a series worth drawing on a plot `columns` screen pixels wide: the flat runs are
/// reduced to their two ends, and when several values fall on the same pixel only the lowest and
/// the highest are kept. Pixel columns are cut on time, so they do not shimmer while scrolling.
fn visible_points(series: &Series, columns: f32) -> Vec<(f32, f32)> {
    let mut points: Vec<(f32, f32)> = Vec::with_capacity(series.len().min(2 * columns as usize + 4));
    if series.len() as f32 <= 2.0 * columns {
        series.iter().for_each(|&p| extend(&mut points, p));
        return points;
    }
    let width = WINDOW / columns.max(1.0);
    let mut values = series.iter().copied().peekable();
    while let Some(first) = values.next() {
        let column = (first.0 / width).floor();
        let (mut low, mut high) = (first, first);
        while let Some(&p) = values.peek().filter(|p| (p.0 / width).floor() == column) {
            values.next();
            if p.1 < low.1 {
                low = p;
            }
            if p.1 > high.1 {
                high = p;
            }
        }
        let (a, b) = if low.0 <= high.0 { (low, high) } else { (high, low) };
        extend(&mut points, a);
        extend(&mut points, b);
    }
    // The curve still ends on the current value.
    if let Some(&last) = series.back() {
        extend(&mut points, last);
    }
    points
}

/// Draws the node's curves in an area of `size`, the most recent on the right, then the
/// legend (name and current value of each channel) in one or two columns of the same width.
/// `scale` is the drawing scale (thicknesses and margins), that of the editor.
pub fn draw(ui: &mut egui::Ui, size: Vec2, series: &[(String, Series)], now: f32, scale: f32) {
    let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter_at(area.expand(scale));
    p.rect_filled(area, theme::RADIUS_SMALL as f32 * scale, theme::BACKGROUND_HOLLOW);
    let (min, max) = bounds(series);
    let to_screen = |t: f32, v: f32| -> Pos2 {
        let x = area.right() - (now - t) / WINDOW * area.width();
        // A margin above and below so that the extremes are not drawn on the edges.
        let margin = theme::SPACE_XS * scale;
        let y = area.bottom() - margin - (v - min) / (max - min) * (area.height() - 2.0 * margin);
        pos2(x, y)
    };
    // Reference lines: zero (if within the range) and four very discreet graduations.
    for i in 1..4 {
        let y = area.top() + area.height() * i as f32 / 4.0;
        p.line_segment([pos2(area.left(), y), pos2(area.right(), y)], Stroke::new(theme::STROKE * scale, theme::GRID));
    }
    if min < 0.0 && max > 0.0 {
        let y = to_screen(now, 0.0).y;
        p.line_segment([pos2(area.left(), y), pos2(area.right(), y)], Stroke::new(theme::STROKE * scale, Color32::from_gray(70)));
    }
    // Width of the plot in physical pixels, zoom of the node layer included.
    let zoom = ui.ctx().layer_transform_to_global(ui.layer_id()).map_or(1.0, |t| t.scaling);
    let columns = (area.width() * zoom * ui.ctx().pixels_per_point()).ceil().max(1.0);
    for (i, (_, s)) in series.iter().enumerate() {
        let points: Vec<Pos2> = visible_points(s, columns).into_iter().map(|(t, v)| to_screen(t, v)).collect();
        if points.len() >= 2 {
            p.add(egui::Shape::line(points, Stroke::new(theme::STROKE_ACCENT * scale, COLORS[i % COLORS.len()])));
        }
    }
    // No outline: the plot is a recessed surface, the node card around it is the only frame.

    // Legend: one column up to 4 channels, two beyond.
    let displayed = series.len().min(LEGEND_MAX);
    let columns = if series.len() <= 4 { 1 } else { 2 };
    let font = egui::TextStyle::Small.resolve(ui.style());
    let height = ui.fonts_mut(|f| f.row_height(&font)) + theme::SPACE_2XS * scale;
    let gap = theme::SPACE_S * scale;
    let width_cell = (size.x - gap * (columns - 1) as f32) / columns as f32;
    let lines = displayed.div_ceil(columns);
    let (legend, _) = ui.allocate_exact_size(vec2(size.x, height * lines as f32), egui::Sense::hover());
    let p = ui.painter_at(legend);
    let dot = theme::SPACE_XS * scale;
    let name_x = theme::SPACE_M * scale;
    for (i, (name, s)) in series.iter().enumerate().take(displayed) {
        let (col, line) = (i % columns, i / columns);
        let x0 = legend.left() + col as f32 * (width_cell + gap);
        let cell = Rect::from_min_size(pos2(x0, legend.top() + line as f32 * height), vec2(width_cell, height));
        let color = COLORS[i % COLORS.len()];
        let v = s.back().map_or(0.0, |(_, v)| *v);
        p.circle_filled(pos2(cell.left() + dot, cell.center().y), dot * 0.5, color);
        // The value keeps its place at the right; the name takes the room left, cut to fit.
        let value = theme::format_value(v);
        let value_galley = ui.fonts_mut(|f| f.layout_no_wrap(value.clone(), font.clone(), color));
        let room = (cell.width() - name_x - value_galley.size().x - gap).max(0.0);
        let name = fit_name(ui, name, &font, room);
        p.text(pos2(cell.left() + name_x, cell.center().y), Align2::LEFT_CENTER, name, font.clone(), theme::TEXT_SOFT);
        p.text(pos2(cell.right(), cell.center().y), Align2::RIGHT_CENTER, value, font.clone(), color);
    }
    if series.len() > displayed {
        ui.label(egui::RichText::new(projekt_i18n::t!("curves.more_channels", count = series.len() - displayed)).small().color(theme::TEXT_SOFT));
    }
}

/// `name` cut (with an ellipsis) so that it fits in `room` pixels in `font`.
fn fit_name(ui: &mut egui::Ui, name: &str, font: &egui::FontId, room: f32) -> String {
    let width = |s: &str| ui.fonts_mut(|f| f.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE).size().x);
    if width(name) <= room {
        return name.to_string();
    }
    let mut chars: Vec<char> = name.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let mut candidate: String = chars.iter().collect();
        candidate.push('…');
        if width(&candidate) <= room {
            return candidate;
        }
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(v: f32) -> Vec<(String, f32)> {
        vec![("a".into(), v), ("b".into(), -v)]
    }

    #[test]
    fn only_the_points_that_show_are_drawn() {
        let series = |f: fn(usize) -> f32| -> Series { (0..300).map(|i| (i as f32 / 60.0, f(i))).collect() };
        // Flat: the two ends. Wide enough: every point of a slope.
        assert_eq!(visible_points(&series(|_| 1.0), 500.0).len(), 2);
        assert_eq!(visible_points(&series(|_| 1.0), 30.0).len(), 2);
        assert_eq!(visible_points(&series(|i| i as f32), 500.0).len(), 300);
        // Narrow plot: at most two points per pixel column, the extremes and the last value kept.
        let wave = series(|i| if i == 100 { 9.0 } else { (i % 3) as f32 });
        let points = visible_points(&wave, 30.0);
        assert!(points.len() <= 2 * 31 + 1, "{}", points.len());
        assert!(points.iter().any(|p| p.1 == 9.0));
        assert_eq!(points.last(), wave.back());
        assert!(points.windows(2).all(|w| w[0].0 <= w[1].0));
    }

    #[test]
    fn history_keeps_only_a_few_seconds() {
        let mut h = ChannelHistory::default();
        let n = NodeId(1);
        for i in 0..200 {
            h.save(n, i as f32 * 0.1, &c(i as f32));
        }
        let s = h.series(n);
        assert_eq!(s.len(), 2);
        let first = s[0].1.front().unwrap().0;
        let last = s[0].1.back().unwrap().0;
        assert!(last - first <= WINDOW + 1e-3);
        assert!(s[0].1.len() > 40 && s[0].1.len() <= 52);
    }

    #[test]
    fn vanished_channels_and_deleted_nodes_are_forgotten() {
        let mut h = ChannelHistory::default();
        h.save(NodeId(1), 0.0, &c(1.0));
        h.save(NodeId(2), 0.0, &c(1.0));
        h.save(NodeId(1), 0.1, &[("a".into(), 2.0)]);
        assert_eq!(h.series(NodeId(1)).len(), 1);
        h.keep(|n| n == NodeId(2));
        assert!(h.series(NodeId(1)).is_empty());
        h.save(NodeId(2), 0.2, &[]);
        assert!(h.series(NodeId(2)).is_empty());
    }

    #[test]
    fn time_going_backwards_restarts_from_zero_and_bounds_are_safe() {
        let mut h = ChannelHistory::default();
        h.save(NodeId(1), 10.0, &c(1.0));
        h.save(NodeId(1), 0.5, &c(2.0));
        assert_eq!(h.series(NodeId(1))[0].1.len(), 1);
        assert_eq!(bounds(&[]), (-1.0, 1.0));
        let (min, max) = bounds(h.series(NodeId(1)));
        assert!(min < -2.0 && max > 2.0);
        // A non-finite value is ignored.
        h.save(NodeId(1), 0.6, &[("a".into(), f32::NAN), ("b".into(), 1.0)]);
        assert_eq!(h.series(NodeId(1))[0].1.len(), 1);
    }
}
