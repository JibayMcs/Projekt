//! Handles of the four alignment nodes (corner pin, grid, mask, edge blend), read from their
//! parameters and written back.

use std::collections::BTreeSet;

use egui::{Pos2, Rect};
use projekt_graph::{Command, Node, ParamValue, registry};

use super::geometry::{HANDLE_RADIUS, LINE_TOLERANCE, nearest, project_on_segment, to_screen};

const QUAD: [&str; 4] = ["top_left", "top_right", "bottom_right", "bottom_left"];
const BLEND: [&str; 4] = ["left", "right", "top", "bottom"];
pub const MIN_POLYGON: usize = 3;
pub const MAX_POLYGON: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Quad,
    Grid { cols: usize },
    Polygon,
    /// Left, right, top, bottom widths: four lines.
    Blend,
}

/// Handles of a target in the normalized frame of the image.
#[derive(Debug, Clone, PartialEq)]
pub struct Model {
    pub shape: Shape,
    pub points: Vec<[f32; 2]>,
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
    pub fn constrain(&self, i: usize, p: [f32; 2]) -> [f32; 2] {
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
    pub fn screen(&self, image: Rect) -> Vec<Pos2> {
        self.points.iter().map(|p| to_screen(image, *p)).collect()
    }

    /// Ends of the full line of a blend handle, on screen.
    pub fn blend_line(&self, image: Rect, i: usize) -> [Pos2; 2] {
        let p = self.points[i];
        if i < 2 {
            [to_screen(image, [p[0], 0.0]), to_screen(image, [p[0], 1.0])]
        } else {
            [to_screen(image, [0.0, p[1]]), to_screen(image, [1.0, p[1]])]
        }
    }

    /// Handle under the pointer.
    pub fn pick(&self, image: Rect, screen: &[Pos2], p: Pos2) -> Option<usize> {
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
