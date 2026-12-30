//! Snapping of the surfaces while they are dragged: to the corners and the edges of the other
//! surfaces, to the borders and the centre of the output. Pure functions, in the normalized frame of
//! the output; the reach is given in screen points.
//!
//! A snapped coordinate is a copy of the coordinate it snapped to, never the result of a sum: two
//! corners snapped together are equal bit for bit, so no gap or overlap is left between surfaces.

/// Farther than any rounding of a shift, far below a pixel (0.02 pixel at 1920): a point this close
/// to what it snapped to takes its exact coordinates.
const EXACT: f32 = 1e-5;
/// Lines of the output that attract, on each axis: borders and centre.
const LINES: [f32; 3] = [0.0, 0.5, 1.0];

/// What attracts the dragged points, besides the output itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Targets {
    pub points: Vec<[f32; 2]>,
    pub edges: Vec<[[f32; 2]; 2]>,
}

/// What a drag snapped to, to be shown.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Guide {
    /// A corner of another surface.
    Point([f32; 2]),
    /// An edge of another surface.
    Edge([[f32; 2]; 2]),
    /// A vertical line of the output, at this x.
    X(f32),
    /// A horizontal line of the output, at this y.
    Y(f32),
}

/// Best attraction found so far: distance (screen points), shift, guide.
type Best<T> = Option<(f32, T, Guide)>;

fn keep<T>(best: &mut Best<T>, distance: f32, shift: T, guide: Guide, reach: f32) {
    // NaN is never within reach.
    if distance <= reach && best.as_ref().is_none_or(|b| distance < b.0) {
        *best = Some((distance, shift, guide));
    }
}

/// Moves `points` together onto what attracts them within `reach` screen points, and says what they
/// snapped to (nothing: the points are unchanged). `centre`: a point that only looks for the centre
/// of the output (the middle of a whole surface). `scale`: size of the output image on screen.
///
/// A corner of another surface wins over everything else. Failing that, each axis is free: a
/// border of the output on one, a straight edge of a surface on the other.
pub fn snap(points: &mut [[f32; 2]], centre: Option<[f32; 2]>, targets: &Targets, scale: [f32; 2], reach: f32) -> Vec<Guide> {
    let mut corner: Best<[f32; 2]> = None;
    for p in points.iter() {
        for t in &targets.points {
            let d = [t[0] - p[0], t[1] - p[1]];
            keep(&mut corner, (d[0] * scale[0]).hypot(d[1] * scale[1]), d, Guide::Point(*t), reach);
        }
    }
    let (shift, guides) = if let Some((_, d, guide)) = corner {
        (d, vec![guide])
    } else {
        let (mut x, mut y): (Best<f32>, Best<f32>) = (None, None);
        let mut slanted: Best<[f32; 2]> = None;
        let mut lines = |p: [f32; 2], at: &[f32]| {
            for &v in at {
                keep(&mut x, ((v - p[0]) * scale[0]).abs(), v - p[0], Guide::X(v), reach);
                keep(&mut y, ((v - p[1]) * scale[1]).abs(), v - p[1], Guide::Y(v), reach);
            }
        };
        for p in points.iter() {
            lines(*p, &LINES);
        }
        if let Some(c) = centre {
            lines(c, &LINES[1..2]);
        }
        for p in points.iter() {
            for e in &targets.edges {
                let q = project(*e, *p, scale);
                let d = [q[0] - p[0], q[1] - p[1]];
                let distance = (d[0] * scale[0]).hypot(d[1] * scale[1]);
                // A straight edge only holds one axis: the other stays free to snap as well.
                if e[0][0] == e[1][0] {
                    keep(&mut x, distance, d[0], Guide::Edge(*e), reach);
                } else if e[0][1] == e[1][1] {
                    keep(&mut y, distance, d[1], Guide::Edge(*e), reach);
                } else {
                    keep(&mut slanted, distance, d, Guide::Edge(*e), reach);
                }
            }
        }
        let nearest_axis = x.iter().chain(&y).map(|b| b.0).fold(f32::INFINITY, f32::min);
        match slanted {
            Some((distance, d, guide)) if distance < nearest_axis => (d, vec![guide]),
            _ => ([x.map_or(0.0, |b| b.1), y.map_or(0.0, |b| b.1)], x.into_iter().chain(y).map(|b| b.2).collect()),
        }
    };
    if guides.is_empty() {
        return guides;
    }
    for p in points.iter_mut() {
        *p = settle([p[0] + shift[0], p[1] + shift[1]], &guides, targets, scale);
    }
    guides
}

/// Removes the rounding of a shift: the point takes the exact coordinates of what it is on. Every
/// corner is looked at, not only the one that attracted: a whole edge moved against another one of
/// the same length has two corners to match.
fn settle(p: [f32; 2], guides: &[Guide], targets: &Targets, scale: [f32; 2]) -> [f32; 2] {
    let near = |a: f32, b: f32| (a - b).abs() <= EXACT;
    if let Some(t) = targets.points.iter().find(|t| near(t[0], p[0]) && near(t[1], p[1])) {
        return *t;
    }
    let mut p = p;
    for g in guides {
        match *g {
            Guide::X(v) if near(p[0], v) => p[0] = v,
            Guide::Y(v) if near(p[1], v) => p[1] = v,
            Guide::Edge(e) => {
                let q = project(e, p, scale);
                if near(q[0], p[0]) && near(q[1], p[1]) {
                    p = q;
                }
            }
            _ => {}
        }
    }
    p
}

/// Point of the edge nearest to `p` as seen on screen. On a straight edge, the held coordinate is
/// exactly the one of the edge.
fn project([a, b]: [[f32; 2]; 2], p: [f32; 2], scale: [f32; 2]) -> [f32; 2] {
    let ab = [(b[0] - a[0]) * scale[0], (b[1] - a[1]) * scale[1]];
    let ap = [(p[0] - a[0]) * scale[0], (p[1] - a[1]) * scale[1]];
    let len2 = ab[0] * ab[0] + ab[1] * ab[1];
    if len2 <= f32::EPSILON {
        return a;
    }
    let t = ((ap[0] * ab[0] + ap[1] * ab[1]) / len2).clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCALE: [f32; 2] = [1600.0, 900.0];

    fn targets() -> Targets {
        let c = [[0.313, 0.217], [0.613, 0.217], [0.613, 0.717], [0.313, 0.717]];
        Targets { points: c.to_vec(), edges: (0..4).map(|i| [c[i], c[(i + 1) % 4]]).collect() }
    }

    #[test]
    fn a_corner_takes_the_exact_coordinates_of_the_other() {
        // 6 points away on screen on each axis, for a reach of 10.
        let mut p = [[0.313 + 6.0 / 1600.0, 0.217 - 6.0 / 900.0]];
        let guides = snap(&mut p, None, &targets(), SCALE, 10.0);
        assert_eq!(p[0], [0.313, 0.217]);
        assert_eq!(guides, vec![Guide::Point([0.313, 0.217])]);
    }

    #[test]
    fn the_reach_is_in_screen_points() {
        // The same gap is within reach on a small image, not on a large one.
        let start = [[0.313 + 0.02, 0.217 + 0.02]];
        let mut p = start;
        assert!(snap(&mut p, None, &targets(), SCALE, 10.0).is_empty());
        assert_eq!(p, start);
        assert!(!snap(&mut p, None, &targets(), [400.0, 225.0], 10.0).is_empty());
        assert_eq!(p[0], [0.313, 0.217]);
    }

    #[test]
    fn both_corners_of_an_edge_match_exactly() {
        // A surface as tall as the other, slid against its right edge: the second corner is not the
        // one that attracts, and its own sum would be off by a rounding.
        for k in 0..200 {
            let off = 1e-5 * k as f32;
            let mut p = [[0.613 + off, 0.217 - off], [0.913 + off, 0.217 - off], [0.913 + off, 0.717 - off], [0.613 + off, 0.717 - off]];
            snap(&mut p, None, &targets(), SCALE, 10.0);
            assert_eq!(p[0], [0.613, 0.217]);
            assert_eq!(p[3], [0.613, 0.717]);
        }
    }

    #[test]
    fn a_point_lands_on_a_straight_edge_and_keeps_its_place_along_it() {
        let mut p = [[0.613 - 0.004, 0.4]];
        let guides = snap(&mut p, None, &targets(), SCALE, 10.0);
        assert_eq!(p[0], [0.613, 0.4]);
        assert!(matches!(guides[..], [Guide::Edge(_)]));
    }

    #[test]
    fn a_point_lands_on_a_slanted_edge() {
        let edge = [[0.1, 0.1], [0.5, 0.3]];
        let t = Targets { points: vec![], edges: vec![edge] };
        let mut p = [[0.3, 0.205]];
        assert_eq!(snap(&mut p, None, &t, SCALE, 10.0), vec![Guide::Edge(edge)]);
        assert!(((p[0][1] - 0.1) - (p[0][0] - 0.1) * 0.5).abs() < 1e-6, "{p:?}");
    }

    #[test]
    fn borders_and_centre_of_the_output_hold_each_axis() {
        let none = Targets::default();
        let mut p = [[0.004, 0.996]];
        assert_eq!(snap(&mut p, None, &none, SCALE, 10.0), vec![Guide::X(0.0), Guide::Y(1.0)]);
        assert_eq!(p[0], [0.0, 1.0]);
        let mut p = [[0.503, 0.3]];
        assert_eq!(snap(&mut p, None, &none, SCALE, 10.0), vec![Guide::X(0.5)]);
        assert_eq!(p[0], [0.5, 0.3]);
        // The middle of a surface looks for the centre, never for a border.
        let mut p = [[0.303, 0.2], [0.703, 0.2]];
        assert_eq!(snap(&mut p, Some([0.503, 0.004]), &none, SCALE, 10.0), vec![Guide::X(0.5)]);
        assert!((p[0][0] - 0.3).abs() < 1e-6 && p[0][1] == 0.2);
    }

    #[test]
    fn an_edge_and_a_border_hold_together() {
        // Against the right edge of the other surface and on the horizontal centre line.
        let mut p = [[0.616, 0.504]];
        let guides = snap(&mut p, None, &targets(), SCALE, 10.0);
        assert_eq!(p[0], [0.613, 0.5]);
        assert_eq!(guides.len(), 2);
    }

    #[test]
    fn degenerate_values_never_snap() {
        let flat = Targets { points: vec![], edges: vec![[[0.2, 0.2], [0.2, 0.2]]] };
        let mut p = [[f32::NAN, 0.3]];
        assert!(snap(&mut p, None, &flat, SCALE, 10.0).is_empty());
        let mut p = [[0.2, 0.3]];
        assert!(snap(&mut p, None, &flat, SCALE, 10.0).is_empty());
    }
}
