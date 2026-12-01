//! `geometry.line`: polyline from points given as text, or straight line from A to B cut into
//! N segments. Rendered as a flat ribbon facing a direction, as a tube, or not at all (the path
//! alone, for `geometry.sweep`).
//!
//! The ribbon is built on the CPU, so "facing the camera" is a direction parameter (`facing`,
//! +Z by default, where the default camera looks from).

use super::geometry_common::{GeometryNode, Producer, nonneg_int};
use super::geometry_sweep::{Frame, SweepSpec, circle_profile, sweep};
use crate::geometry::{Contour, Geometry, Mesh, Shape};
use crate::{Context, operator};

/// Parses `x y z` lines (`;` also separates points, `,` and spaces separate numbers; a missing
/// z is 0).
pub(crate) fn parse_points(text: &str) -> Result<Vec<[f32; 3]>, String> {
    let mut out = Vec::new();
    for (n, line) in text.split(['\n', ';']).enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let numbers: Result<Vec<f32>, _> =
            line.split(|c: char| c == ',' || c.is_whitespace()).filter(|s| !s.is_empty()).map(|s| s.parse::<f32>()).collect();
        match numbers {
            Ok(v) if (2..=3).contains(&v.len()) && v.iter().all(|c| c.is_finite()) => out.push([v[0], v[1], v.get(2).copied().unwrap_or(0.0)]),
            _ => return Err(projekt_i18n::t!("engine.geometry.line_bad_point", line = n + 1, text = line)),
        }
    }
    Ok(out)
}

/// Mesh of a path with a thickness: `render` 0 = ribbon, 1 = tube, otherwise nothing.
pub(crate) fn thick_path(points: &[[f32; 3]], closed: bool, render: i32, width: f32, radial: u32, facing: [f32; 3]) -> Result<Mesh, String> {
    fn spec<'a>(points: &'a [[f32; 3]], closed: bool, profile: &'a [[f32; 2]], closed_profile: bool, frame: Frame) -> SweepSpec<'a> {
        SweepSpec {
        path: points,
        closed_path: closed,
        profile,
        closed_profile,
        scale_start: 1.0,
        scale_end: 1.0,
        twist: 0.0,
        frame,
        caps: true,
        // Tube and ribbon are smooth all around.
        smooth_cos: -1.0,
        }
    }
    match render {
        0 => {
            let f = if facing.iter().map(|c| c * c).sum::<f32>() > 1e-12 { facing } else { [0.0, 0.0, 1.0] };
            let h = width * 0.5;
            sweep(&spec(points, closed, &[[-h, 0.0], [h, 0.0]], false, Frame::Facing(f)))
        }
        1 => sweep(&spec(points, closed, &circle_profile(width * 0.5, radial), true, Frame::Transport([0.0, 1.0, 0.0]))),
        _ => Ok(Mesh::new(Vec::new(), Vec::new())),
    }
}

#[derive(Default)]
struct Line;

impl Producer for Line {
    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let p = &ctx.params;
        let (points, closed) = if p.int("source") == 1 {
            let (a, b) = (p.vec3("a"), p.vec3("b"));
            let n = nonneg_int(p, "segments").max(1);
            ((0..=n).map(|i| {
                let t = i as f32 / n as f32;
                std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
            }).collect::<Vec<[f32; 3]>>(), false)
        } else {
            (parse_points(&p.text("points"))?, p.bool("closed"))
        };
        if points.len() < 2 {
            return Err(projekt_i18n::t!("engine.geometry.line_too_short"));
        }
        let mesh = thick_path(&points, closed, p.int("render"), p.float("width"), nonneg_int(p, "radial_segments"), p.vec3("facing"))?;
        Ok(Geometry::from_mesh(mesh).with_shape(Shape { contours: vec![Contour { points, closed }] }))
    }
}

operator!("geometry.line", GeometryNode<Line>);

#[cfg(test)]
mod tests {
    use super::super::geometry_common::tests::*;
    use super::super::geometry_extrude::tests::{assert_sound, inward_triangles};
    use super::*;
    use crate::tests::*;
    use projekt_graph::ParamValue;

    #[test]
    fn points_are_parsed_in_all_the_separators() {
        let p = parse_points("0 0 0\n1,2,3; 4 5\n# comment\n\n").unwrap();
        assert_eq!(p, vec![[0.0, 0.0, 0.0], [1.0, 2.0, 3.0], [4.0, 5.0, 0.0]]);
        assert!(parse_points("1 abc 3").is_err());
        assert!(parse_points("1").is_err());
    }

    #[test]
    fn ribbon_and_tube_have_their_vertices() {
        let points = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
        let ribbon = thick_path(&points, false, 0, 0.2, 8, [0.0, 0.0, 1.0]).unwrap();
        assert_sound(&ribbon);
        assert_eq!(ribbon.vertices.len(), 3 * 2 * 2);
        assert_eq!(inward_triangles(&ribbon), 0);
        let tube = thick_path(&points, false, 1, 0.2, 8, [0.0, 0.0, 1.0]).unwrap();
        assert_sound(&tube);
        assert_eq!(tube.vertices.len(), 3 * 9 + 2 * 8);
        assert!(thick_path(&points, false, 2, 0.2, 8, [0.0, 0.0, 1.0]).unwrap().vertices.is_empty());
    }

    #[test]
    fn straight_line_has_one_more_point_than_segments() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = add_node(&mut g, "geometry.line");
        param(&mut g, n, "source", ParamValue::Int(1));
        param(&mut g, n, "segments", ParamValue::Int(5));
        param(&mut g, n, "render", ParamValue::Int(0));
        param(&mut g, n, "preview_mode", ParamValue::Int(1));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        let geometry = e.geometry(n).expect("geometry");
        assert_eq!(geometry.vertex_count(), 6 * 2 * 2);
        assert_eq!(geometry.shape.as_ref().unwrap().contours[0].points.len(), 6);
        assert!(preview_drawn(&e, n));
    }

    #[test]
    fn a_bad_point_is_an_error_of_the_node() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let n = add_node(&mut g, "geometry.line");
        param(&mut g, n, "points", ParamValue::Text("0 0 0\nx y z".into()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.error(n).is_some());
    }
}
