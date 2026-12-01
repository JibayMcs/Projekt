//! `geometry.circle`: circle, arc or regular polygon in the XY plane (facing +Z), filled or as an
//! outline (a flat ribbon), N segments, optionally rising along Z over its arc (a helix, to sweep
//! a spring).

use super::geometry_common::{GeometryNode, Producer, nonneg_int};
use super::geometry_line::thick_path;
use crate::geometry::{Contour, Geometry, Mesh, Shape, Vertex};
use crate::{Context, operator};

/// Points of the arc and whether it is a full turn (then the last point is not repeated).
pub(crate) fn arc_points(radius: f32, count: u32, start_deg: f32, sweep_deg: f32, rise: f32) -> (Vec<[f32; 3]>, bool) {
    let count = count.max(3);
    let full = sweep_deg >= 360.0 - 1e-3 && rise == 0.0 && sweep_deg <= 360.0 + 1e-3;
    let steps = if full { count } else { count + 1 };
    let span = if full { 360.0 } else { sweep_deg };
    let points = (0..steps)
        .map(|i| {
            let t = i as f32 / count as f32;
            let a = (start_deg + span * t).to_radians();
            [radius * a.cos(), radius * a.sin(), rise * t]
        })
        .collect();
    (points, full)
}

/// Disc (or pie slice) facing +Z.
pub(crate) fn fill(boundary: &[[f32; 3]], radius: f32, full: bool) -> Mesh {
    let uv = |p: [f32; 3]| [0.5 + 0.5 * p[0] / radius, 0.5 - 0.5 * p[1] / radius];
    let mut vertices = vec![Vertex { position: [0.0; 3], normal: [0.0, 0.0, 1.0], uv: [0.5, 0.5] }];
    for p in boundary {
        let position = [p[0], p[1], 0.0];
        vertices.push(Vertex { position, normal: [0.0, 0.0, 1.0], uv: uv(position) });
    }
    let n = boundary.len() as u32;
    let mut indices = Vec::new();
    let last = if full { n } else { n - 1 };
    for i in 0..last {
        indices.extend([0, 1 + i, 1 + (i + 1) % n]);
    }
    Mesh::new(vertices, indices)
}

#[derive(Default)]
struct Circle;

impl Producer for Circle {
    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let p = &ctx.params;
        let radius = p.float("radius");
        let count = if p.int("kind") == 1 { nonneg_int(p, "sides") } else { nonneg_int(p, "segments") };
        let render = p.int("render");
        // A filled shape is flat: the rise only applies to the outline.
        let rise = if render == 0 { 0.0 } else { p.float("rise") };
        let (points, full) = arc_points(radius, count, p.float("start_angle"), p.float("sweep_angle"), rise);
        let geometry = match render {
            0 => {
                let mesh = fill(&points, radius, full);
                let mut outline = points.clone();
                if !full {
                    outline.insert(0, [0.0; 3]);
                }
                return Ok(Geometry::from_mesh(mesh).with_shape(Shape { contours: vec![Contour { points: outline, closed: true }] }));
            }
            1 => Geometry::from_mesh(thick_path(&points, full, 0, p.float("thickness"), 8, [0.0, 0.0, 1.0])?),
            _ => Geometry::from_mesh(Mesh::new(Vec::new(), Vec::new())),
        };
        Ok(geometry.with_shape(Shape { contours: vec![Contour { points, closed: full }] }))
    }
}

operator!("geometry.circle", GeometryNode<Circle>);

#[cfg(test)]
mod tests {
    use super::super::geometry_common::tests::*;
    use super::super::geometry_extrude::tests::{assert_sound, bounds, inward_triangles};
    use super::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    #[test]
    fn full_circle_is_closed_and_arc_is_open() {
        let (full, closed) = arc_points(2.0, 16, 0.0, 360.0, 0.0);
        assert!(closed);
        assert_eq!(full.len(), 16);
        let (arc, closed) = arc_points(2.0, 16, 0.0, 90.0, 0.0);
        assert!(!closed);
        assert_eq!(arc.len(), 17);
        assert!((arc[16][0]).abs() < 1e-5 && (arc[16][1] - 2.0).abs() < 1e-5);
    }

    #[test]
    fn disc_has_unit_normals_and_faces_forward() {
        let (points, full) = arc_points(1.5, 24, 0.0, 360.0, 0.0);
        let m = fill(&points, 1.5, full);
        assert_sound(&m);
        assert_eq!(m.vertices.len(), 25);
        assert_eq!(m.triangle_count(), 24);
        assert_eq!(inward_triangles(&m), 0);
        let (lo, hi) = bounds(&m);
        assert!((hi[0] - 1.5).abs() < 1e-5 && (lo[1] + 1.5).abs() < 1e-5);
    }

    fn evaluate(render: i32, preview: i32) -> Option<(usize, usize, bool)> {
        let mut e = engine()?;
        let mut g = new_history();
        let n = add_node(&mut g, "geometry.circle");
        param(&mut g, n, "render", ParamValue::Int(render));
        param(&mut g, n, "segments", ParamValue::Int(12));
        param(&mut g, n, "preview_mode", ParamValue::Int(preview));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        let g = e.geometry(n).expect("geometry");
        Some((g.vertex_count(), g.shape.as_ref().unwrap().contours[0].points.len(), preview_drawn(&e, n)))
    }

    #[test]
    fn filled_and_outline_circles_render() {
        if let Some((vertices, points, drawn)) = evaluate(0, 0) {
            assert_eq!((vertices, points), (13, 12));
            assert!(drawn);
        }
        if let Some((vertices, _, drawn)) = evaluate(1, 1) {
            assert_eq!(vertices, 13 * 2 * 2);
            assert!(drawn);
        }
        if let Some((vertices, points, _)) = evaluate(2, 0) {
            assert_eq!((vertices, points), (0, 12));
        }
    }
}
