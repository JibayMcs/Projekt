//! From the photo to the projected image: where each corner drawn on the photo falls, how far a
//! plain quad would be from the wall, and the grid that follows it better.
//!
//! A place that was not measured is never made up. It is only deduced when the measurement holds
//! enough around it (dark glass in a measured wall), and is then told apart.

use projekt_graph::structured_light::{CameraMap, Refusal};
use projekt_graph::surfaces::{POINT_MAX, POINT_MIN, Shape, Surface, apply, unit_square_to_quad};

pub type Point = [f64; 2];

/// Places compared along each side of a quad: 16 intervals, that the grids divide.
const LATTICE: usize = 17;
/// Sides of the grids tried, in points.
const GRIDS: [usize; 4] = [3, 5, 9, LATTICE];
/// Fewest measured places to judge a quad.
const MIN_JUDGED: usize = 12;
/// Distance under which a quad follows the wall well enough, in projector pixels.
const FLAT_ENOUGH: f64 = 2.0;

/// Where the image of the project falls on the pixels of the projector: whole, in the middle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    projector: [f64; 2],
    origin: Point,
    size: [f64; 2],
}

impl Frame {
    /// `image`: size of the texture of the output.
    pub fn new(projector: [u32; 2], image: [u32; 2]) -> Self {
        let [w, h] = projector.map(|s| f64::from(s.max(1)));
        let ratio = f64::from(image[0].max(1)) / f64::from(image[1].max(1));
        let size = if w / h > ratio { [h * ratio, h] } else { [w, w / ratio] };
        Self { projector: [w, h], origin: [(w - size[0]) / 2.0, (h - size[1]) / 2.0], size }
    }

    /// False if the image leaves black bands on the projector.
    pub fn fills(&self) -> bool {
        (0..2).all(|k| self.origin[k] < 1.0)
    }

    /// From a pixel of the projector to the coordinates of the output.
    pub fn to_output(self, p: Point) -> [f32; 2] {
        [0, 1].map(|k| (((p[k] - self.origin[k]) / self.size[k]) as f32).clamp(POINT_MIN, POINT_MAX))
    }

    pub fn to_projector(self, p: [f32; 2]) -> Point {
        [0, 1].map(|k| self.origin[k] + f64::from(p[k]) * self.size[k])
    }
}

/// A shape on the photo, in its pixels. Same order of points as a [`Surface`].
#[derive(Debug, Clone, PartialEq)]
pub struct Figure {
    pub shape: Shape,
    pub cols: usize,
    pub rows: usize,
    pub points: Vec<Point>,
}

impl Figure {
    pub fn quad(corners: [Point; 4]) -> Self {
        Self { shape: Shape::Quad, cols: 3, rows: 3, points: corners.to_vec() }
    }

    /// The same kind of shape as a surface, with other points.
    pub fn like(surface: &Surface, points: Vec<Point>) -> Self {
        Self { shape: surface.shape, cols: surface.cols, rows: surface.rows, points }
    }

    /// The four corners, for the shapes that have them.
    pub fn corners(&self) -> Option<[Point; 4]> {
        match self.shape {
            Shape::Quad | Shape::Ellipse => self.points.as_slice().try_into().ok(),
            Shape::Grid => {
                let (c, n) = (self.cols, self.points.len());
                (c >= 2 && n >= 2 * c).then(|| [self.points[0], self.points[c - 1], self.points[n - 1], self.points[n - c]])
            }
            Shape::Triangle | Shape::Polygon => None,
        }
    }

    /// Outline, to be drawn and clicked.
    pub fn outline(&self) -> Vec<Point> {
        if self.shape != Shape::Grid {
            return self.points.clone();
        }
        let (c, r) = (self.cols, self.rows);
        let around = (0..c).chain((1..r).map(|j| j * c + c - 1)).chain((0..c.saturating_sub(1)).rev().map(|i| (r - 1) * c + i)).chain((1..r.saturating_sub(1)).rev().map(|j| j * c));
        around.filter_map(|i| self.points.get(i).copied()).collect()
    }
}

/// Where a point of the photo falls, in projector pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Spot {
    Measured(Point),
    /// Not measured itself, but enough was around it.
    Deduced(Point),
    Missing(Refusal),
}

impl Spot {
    pub fn point(&self) -> Option<Point> {
        match self {
            Self::Measured(p) | Self::Deduced(p) => Some(*p),
            Self::Missing(_) => None,
        }
    }
}

/// A grid that follows the wall under a quad.
#[derive(Debug, Clone, PartialEq)]
pub struct GridFit {
    /// Points on each side.
    pub side: usize,
    pub points: Vec<Point>,
    /// Distance to the wall, as [`Converted::quad_error`].
    pub error: f64,
    /// Inner points deduced from the outline, where nothing was measured.
    pub deduced: usize,
}

/// A figure brought to the projector.
#[derive(Debug, Clone, PartialEq)]
pub struct Converted {
    /// One for each point of the figure.
    pub spots: Vec<Spot>,
    /// Distance between the wall and the plain quad, in projector pixels: 95 % of the measured
    /// places are under it. `None` when too few places can tell.
    pub quad_error: Option<f64>,
    pub grid: Option<GridFit>,
    /// Error above which a grid is worth it.
    pub limit: f64,
    /// The corners cross, or are in line.
    pub folded: bool,
}

impl Converted {
    pub fn complete(&self) -> bool {
        !self.folded && self.spots.iter().all(|s| s.point().is_some())
    }

    /// The error of the quad justifies a grid, and the grid does better.
    pub fn wants_grid(&self) -> bool {
        match (self.quad_error, &self.grid) {
            (Some(quad), Some(grid)) => quad > self.limit && grid.error < 0.7 * quad,
            _ => false,
        }
    }

    /// Shape, columns, rows and points of the surface, in projector pixels. `None` while a point
    /// is missing.
    pub fn surface(&self, figure: &Figure, grid: bool) -> Option<(Shape, usize, usize, Vec<Point>)> {
        if !self.complete() {
            return None;
        }
        match &self.grid {
            Some(fit) if grid && figure.shape == Shape::Quad => Some((Shape::Grid, fit.side, fit.side, fit.points.clone())),
            _ => Some((figure.shape, figure.cols, figure.rows, self.spots.iter().filter_map(Spot::point).collect())),
        }
    }
}

/// Not immediate for many figures: to be called from a thread.
pub fn convert(map: &CameraMap, figure: &Figure) -> Converted {
    let mut spots: Vec<Spot> = figure.points.iter().map(|p| map.locate(*p).map_or_else(Spot::Missing, Spot::Measured)).collect();
    let limit = FLAT_ENOUGH.max(3.0 * map.stats.estimated_error);
    if figure.shape == Shape::Grid {
        fill_grid_spots(&mut spots, figure.cols, figure.rows);
    } else if spots.iter().any(|s| s.point().is_none())
        && let Ok(all) = map.locate_polygon(&figure.points)
    {
        for (spot, p) in spots.iter_mut().zip(all) {
            if spot.point().is_none() {
                *spot = Spot::Deduced(p);
            }
        }
    }
    let mut converted = Converted { spots, quad_error: None, grid: None, limit, folded: false };
    if !matches!(figure.shape, Shape::Quad | Shape::Ellipse) {
        return converted;
    }
    let square = |p: &[Point]| unit_square_to_quad(<[Point; 4]>::try_from(p).ok()?.map(|p| p.map(|c| c as f32)));
    let Some(on_photo) = square(&figure.points) else {
        converted.folded = true;
        return converted;
    };
    let corners: Vec<Point> = converted.spots.iter().filter_map(Spot::point).collect();
    if corners.len() < 4 {
        return converted;
    }
    let Some(on_projector) = square(&corners) else {
        converted.folded = true;
        return converted;
    };
    if figure.shape == Shape::Ellipse {
        return converted;
    }

    let part = |i: usize| i as f64 / (LATTICE - 1) as f64;
    let lattice: Vec<Option<Point>> = (0..LATTICE * LATTICE).map(|i| map.locate(apply(&on_photo, [part(i % LATTICE), part(i / LATTICE)])).ok()).collect();
    if lattice.iter().flatten().count() < MIN_JUDGED {
        return converted;
    }
    let error = |place: &dyn Fn(f64, f64) -> Point| {
        let mut all: Vec<f64> = (lattice.iter().enumerate())
            .filter_map(|(i, p)| {
                let (p, q) = ((*p)?, place(part(i % LATTICE), part(i / LATTICE)));
                Some((p[0] - q[0]).hypot(p[1] - q[1]))
            })
            .collect();
        all.sort_unstable_by(f64::total_cmp);
        all[(all.len() - 1) * 95 / 100]
    };
    let quad_error = error(&|u, v| apply(&on_projector, [u, v]));
    converted.quad_error = Some(quad_error);
    if quad_error <= limit {
        return converted;
    }
    for side in GRIDS {
        let step = (LATTICE - 1) / (side - 1);
        let mut points: Vec<Option<Point>> = (0..side * side).map(|i| lattice[i / side * step * LATTICE + i % side * step]).collect();
        // The corners are those of the quad, even deduced.
        for (i, corner) in [0, side - 1, side * side - 1, side * (side - 1)].into_iter().zip(&corners) {
            points[i] = Some(*corner);
        }
        let Some(deduced) = fill_inside(&mut points, side, side) else { continue };
        let points: Vec<Point> = points.into_iter().flatten().collect();
        let error = error(&|u, v| {
            let at = |t: f64| ((t * (side - 1) as f64) as usize).min(side - 2);
            let (i, j) = (at(u), at(v));
            let (s, t) = (u * (side - 1) as f64 - i as f64, v * (side - 1) as f64 - j as f64);
            let p = |i: usize, j: usize| points[j * side + i];
            [0, 1].map(|k| (p(i, j)[k] * (1.0 - s) + p(i + 1, j)[k] * s) * (1.0 - t) + (p(i, j + 1)[k] * (1.0 - s) + p(i + 1, j + 1)[k] * s) * t)
        });
        if converted.grid.as_ref().is_none_or(|g| error < g.error) {
            converted.grid = Some(GridFit { side, points, error, deduced });
        }
        if error <= limit {
            break;
        }
    }
    converted
}

fn fill_grid_spots(spots: &mut [Spot], cols: usize, rows: usize) {
    let mut points: Vec<Option<Point>> = spots.iter().map(Spot::point).collect();
    if fill_inside(&mut points, cols, rows).is_some() {
        for (spot, p) in spots.iter_mut().zip(points) {
            if let (Spot::Missing(_), Some(p)) = (&spot, p) {
                *spot = Spot::Deduced(p);
            }
        }
    }
}

/// Fills the inner points of a grid from its outline (Coons patch), and gives their number.
/// `None`, without any change, if a point of the outline is missing.
fn fill_inside(points: &mut [Option<Point>], cols: usize, rows: usize) -> Option<usize> {
    if cols < 2 || rows < 2 || points.len() != cols * rows {
        return None;
    }
    let border = |i: usize, j: usize| i == 0 || j == 0 || i == cols - 1 || j == rows - 1;
    if (0..points.len()).any(|k| border(k % cols, k / cols) && points[k].is_none()) {
        return None;
    }
    let edge: Vec<Point> = points.iter().map(|p| p.unwrap_or_default()).collect();
    let at = |i: usize, j: usize| edge[j * cols + i];
    let mut filled = 0;
    for k in 0..points.len() {
        if points[k].is_some() {
            continue;
        }
        let (i, j) = (k % cols, k / cols);
        let (u, v) = (i as f64 / (cols - 1) as f64, j as f64 / (rows - 1) as f64);
        points[k] = Some([0, 1].map(|c| {
            let sides = (1.0 - v) * at(i, 0)[c] + v * at(i, rows - 1)[c] + (1.0 - u) * at(0, j)[c] + u * at(cols - 1, j)[c];
            let top = (1.0 - u) * at(0, 0)[c] + u * at(cols - 1, 0)[c];
            let bottom = (1.0 - u) * at(0, rows - 1)[c] + u * at(cols - 1, rows - 1)[c];
            sides - (1.0 - v) * top - v * bottom
        }));
        filled += 1;
    }
    Some(filled)
}

/// True if a shape found in the photo is on the measured wall. The border of the projected light
/// is a fine rectangle too, with nothing measured around it.
pub fn stands_on_wall(map: &CameraMap, corners: &[Point; 4]) -> bool {
    let center = [0, 1].map(|k| corners.iter().map(|p| p[k]).sum::<f64>() / 4.0);
    let size = corners.iter().map(|p| (p[0] - center[0]).hypot(p[1] - center[1])).fold(0.0, f64::max);
    let grow = 1.0 + (6.0 / size.max(1.0)).max(0.04);
    let around: Vec<Point> = corners.iter().map(|p| [0, 1].map(|k| center[k] + (p[k] - center[k]) * grow)).collect();
    const STEPS: usize = 12;
    let measured = (0..4 * STEPS).filter(|n| {
        let (a, b, t) = (around[n / STEPS], around[(n / STEPS + 1) % 4], (n % STEPS) as f64 / STEPS as f64);
        map.locate([0, 1].map(|k| a[k] + (b[k] - a[k]) * t)).is_ok()
    });
    measured.count() >= 3 * STEPS
}
