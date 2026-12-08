//! `geometry.sweep`: a profile (circle, or the 2D shape of a Geometry input) moved along a path
//! (the outline of `geometry.line` or `geometry.circle`): tubes, ribbons, springs.
//!
//! The profile lies in the XY plane and is placed in a frame (N, B, T) at each path point, T being
//! the tangent. The frame is carried along the path without spinning (parallel transport), or
//! kept facing a given direction (ribbons). [`sweep`] is also used by `geometry.line` and
//! `geometry.circle` to give their outline a thickness.

use super::geometry_common::{GeometryNode, Producer};
use super::geometry_extrude::{P2, clean, contour_entries, signed_area, triangulate};
use crate::geometry::{Geometry, Mesh, Vertex};
use crate::{Context, operator};

type V3 = [f32; 3];

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn length(a: V3) -> f32 {
    dot(a, a).sqrt()
}
fn normalized(a: V3) -> Option<V3> {
    let l = length(a);
    (l > 1e-12).then(|| mul(a, 1.0 / l))
}

/// Any unit vector perpendicular to `t`.
fn perpendicular(t: V3) -> V3 {
    let axis = if t[0].abs() < 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    normalized(cross(t, axis)).map(|c| normalized(cross(c, t)).unwrap_or(c)).unwrap_or([0.0, 0.0, 1.0])
}

/// How the profile is oriented along the path.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Frame {
    /// Rotation-minimizing frame, starting as close as possible to this "up" direction.
    Transport(V3),
    /// The profile's B axis faces this direction as much as possible (a ribbon facing the viewer).
    Facing(V3),
}

pub(crate) struct SweepSpec<'a> {
    pub path: &'a [V3],
    pub closed_path: bool,
    /// Profile in the XY plane. A closed profile is oriented counter-clockwise by [`sweep`].
    pub profile: &'a [P2],
    pub closed_profile: bool,
    pub scale_start: f32,
    pub scale_end: f32,
    /// Total rotation of the profile around the path, in degrees.
    pub twist: f32,
    pub frame: Frame,
    /// Close the ends of an open path (closed profile only).
    pub caps: bool,
    /// Cosine of the angle above which a profile corner is smooth.
    pub smooth_cos: f32,
}

fn clean_path(points: &[V3], closed: bool) -> Vec<V3> {
    let mut out: Vec<V3> = Vec::with_capacity(points.len());
    for &p in points {
        if out.last().is_none_or(|&l| length(sub(p, l)) > 1e-7) {
            out.push(p);
        }
    }
    if closed {
        while out.len() > 1 && length(sub(out[0], out[out.len() - 1])) <= 1e-7 {
            out.pop();
        }
    }
    out
}

/// Frames (tangent, N, B) of each path point.
fn frames(path: &[V3], closed: bool, frame: Frame, twist: f32, fractions: &[f32]) -> Vec<(V3, V3, V3)> {
    let n = path.len();
    let tangents: Vec<V3> = (0..n)
        .map(|i| {
            let (a, b) = if closed {
                (path[(i + n - 1) % n], path[(i + 1) % n])
            } else {
                (path[i.saturating_sub(1)], path[(i + 1).min(n - 1)])
            };
            // Unit chords, so that a long segment next to a short one does not tilt the tangent.
            let t = add(normalized(sub(path[i], a)).unwrap_or([0.0; 3]), normalized(sub(b, path[i])).unwrap_or([0.0; 3]));
            normalized(t).or_else(|| normalized(sub(b, a))).unwrap_or([0.0, 0.0, 1.0])
        })
        .collect();
    let mut normals: Vec<V3> = Vec::with_capacity(n);
    match frame {
        Frame::Facing(f) => {
            for t in &tangents {
                let side = normalized(cross(*t, f)).or_else(|| normals.last().copied()).unwrap_or_else(|| perpendicular(*t));
                normals.push(side);
            }
        }
        Frame::Transport(up) => {
            let t0 = tangents[0];
            // Start with N = the component of `up` perpendicular to the tangent... rotated so that
            // B (= T x N) is the "up" side: N = B x T with B ~ up.
            let b0 = normalized(sub(up, mul(t0, dot(up, t0)))).unwrap_or_else(|| perpendicular(t0));
            normals.push(cross(b0, t0));
            for i in 1..n {
                let previous = normals[i - 1];
                let t = tangents[i];
                let projected = sub(previous, mul(t, dot(previous, t)));
                normals.push(normalized(projected).unwrap_or_else(|| perpendicular(t)));
            }
            if closed {
                // Spread the angle left over by the transport on the whole loop.
                let t = tangents[0];
                let wrapped = sub(normals[n - 1], mul(t, dot(normals[n - 1], t)));
                if let Some(w) = normalized(wrapped) {
                    let angle = dot(cross(w, normals[0]), t).atan2(dot(w, normals[0]));
                    for i in 0..n {
                        let a = angle * fractions[i];
                        let (t, nn) = (tangents[i], normals[i]);
                        normals[i] = add(mul(nn, a.cos()), mul(cross(t, nn), a.sin()));
                    }
                }
            }
        }
    }
    (0..n)
        .map(|i| {
            let (t, nn) = (tangents[i], normals[i]);
            let a = twist.to_radians() * fractions[i];
            let b = cross(t, nn);
            let (n2, b2) = if a == 0.0 {
                (nn, b)
            } else {
                (add(mul(nn, a.cos()), mul(b, a.sin())), add(mul(b, a.cos()), mul(nn, -a.sin())))
            };
            (t, n2, b2)
        })
        .collect()
}

/// Sweeps the profile along the path.
pub(crate) fn sweep(spec: &SweepSpec<'_>) -> Result<Mesh, String> {
    let path = clean_path(spec.path, spec.closed_path);
    let closed_path = spec.closed_path && path.len() >= 3;
    let mut profile = clean(spec.profile, spec.closed_profile);
    let closed_profile = spec.closed_profile && profile.len() >= 3;
    if path.len() < 2 || profile.len() < 2 {
        return Err(projekt_i18n::t!("engine.geometry.sweep_degenerate"));
    }
    if closed_profile && signed_area(&profile) < 0.0 {
        profile.reverse();
    }

    // Arc length along the path.
    let mut cumulative = vec![0.0f32; path.len()];
    for i in 1..path.len() {
        cumulative[i] = cumulative[i - 1] + length(sub(path[i], path[i - 1]));
    }
    let total = cumulative[path.len() - 1] + if closed_path { length(sub(path[0], path[path.len() - 1])) } else { 0.0 };
    let total = total.max(1e-12);
    let fractions: Vec<f32> = cumulative.iter().map(|c| c / total).collect();
    let frames = frames(&path, closed_path, spec.frame, spec.twist, &fractions);

    let entries = contour_entries(&profile, closed_profile, spec.smooth_cos);
    // Path stations; a closed path ends with a copy of its first point (seam).
    let mut stations: Vec<usize> = (0..path.len()).collect();
    if closed_path {
        stations.push(0);
    }
    let scale_at = |f: f32| spec.scale_start + (spec.scale_end - spec.scale_start) * f;
    // Frame of a station: the seam of a closed path repeats the first one, fully twisted.
    let frame_of = |i: usize, f: f32| -> (V3, V3, V3) {
        let (t, n, b) = frames[i];
        if f >= 1.0 && closed_path {
            let a = spec.twist.to_radians();
            (t, add(mul(n, a.cos()), mul(b, a.sin())), add(mul(b, a.cos()), mul(n, -a.sin())))
        } else {
            (t, n, b)
        }
    };
    let place = |i: usize, f: f32, q: P2| -> V3 {
        let (_, n, b) = frame_of(i, f);
        let s = scale_at(f);
        add(path[i], add(mul(n, q[0] * s), mul(b, q[1] * s)))
    };

    let mut vertices: Vec<Vertex> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    // Open profiles are surfaces: build them twice, the second time facing the other way.
    for pass in 0..if closed_profile { 1 } else { 2 } {
        let flip = pass == 1;
        let start = vertices.len() as u32;
        for (k, &i) in stations.iter().enumerate() {
            let f = if closed_path && k == stations.len() - 1 { 1.0 } else { fractions[i] };
            let (_, n, b) = frame_of(i, f);
            for e in &entries {
                let normal3 = add(mul(n, e.normal[0]), mul(b, e.normal[1]));
                let normal3 = normalized(normal3).unwrap_or(b);
                vertices.push(Vertex {
                    position: place(i, f, e.pos),
                    normal: if flip { mul(normal3, -1.0) } else { normal3 },
                    uv: [e.u, f],
                });
            }
        }
        let width = entries.len() as u32;
        for r in 0..stations.len() as u32 - 1 {
            for (e, entry) in entries.iter().enumerate() {
                if !entry.connect {
                    continue;
                }
                let e = e as u32;
                // `a` is the ring ahead along the path, `b` the one behind.
                let (b0, b1) = (start + r * width + e, start + r * width + e + 1);
                let (a0, a1) = (start + (r + 1) * width + e, start + (r + 1) * width + e + 1);
                if flip {
                    indices.extend([a0, a1, b0, a1, b1, b0]);
                } else {
                    indices.extend([a0, b0, a1, a1, b0, b1]);
                }
            }
        }
    }

    // Flat caps.
    if spec.caps && closed_profile && !closed_path {
        let triangles = triangulate(&[profile.clone()]);
        let reference = profile.iter().fold(1e-6f32, |m, p| m.max(p[0].abs()).max(p[1].abs())) * 2.0;
        for end in [false, true] {
            let i = if end { path.len() - 1 } else { 0 };
            let f = fractions[i];
            if scale_at(f).abs() < 1e-6 {
                continue;
            }
            let (t, _, _) = frames[i];
            let normal = if end { t } else { mul(t, -1.0) };
            let base = vertices.len() as u32;
            for q in &profile {
                vertices.push(Vertex { position: place(i, f, *q), normal, uv: [0.5 + q[0] / reference, 0.5 - q[1] / reference] });
            }
            for c in triangles.as_chunks::<3>().0 {
                if end {
                    indices.extend([base + c[0], base + c[1], base + c[2]]);
                } else {
                    indices.extend([base + c[0], base + c[2], base + c[1]]);
                }
            }
        }
    }
    Ok(Mesh::new(vertices, indices))
}

/// Regular circular profile of radius `r`.
pub(crate) fn circle_profile(r: f32, segments: u32) -> Vec<P2> {
    let n = segments.max(3);
    (0..n)
        .map(|i| {
            let a = std::f32::consts::TAU * i as f32 / n as f32;
            [r * a.cos(), r * a.sin()]
        })
        .collect()
}

#[derive(Default)]
struct Sweep;

impl Producer for Sweep {
    const INPUTS: &'static [&'static str] = &["path", "profile"];

    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let input = ctx.geometry("path").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
        let shape = input.shape.as_ref().ok_or_else(|| projekt_i18n::t!("engine.geometry.path_missing"))?;
        let contour = shape.contours.iter().find(|c| c.points.len() >= 2).ok_or_else(|| projekt_i18n::t!("engine.geometry.path_missing"))?;
        let p = &ctx.params;

        let (profile, closed_profile) = match ctx.geometry("profile") {
            Some(g) => {
                let shape = g.shape.as_ref().ok_or_else(|| projekt_i18n::t!("engine.geometry.shape_missing"))?;
                let c = shape.contours.iter().find(|c| c.points.len() >= 2).ok_or_else(|| projekt_i18n::t!("engine.geometry.shape_missing"))?;
                (c.points.iter().map(|q| [q[0], q[1]]).collect::<Vec<P2>>(), c.closed)
            }
            None => (circle_profile(p.float("radius"), p.int("profile_segments").max(3) as u32), true),
        };
        // The built-in circle is smooth all around; the corners of a given profile stay sharp.
        let smooth_cos = if ctx.geometry("profile").is_some() { 40f32.to_radians().cos() } else { -1.0 };
        let up = p.vec3("up");
        let spec = SweepSpec {
            path: &contour.points,
            closed_path: contour.closed,
            profile: &profile,
            closed_profile,
            scale_start: p.float("scale_start"),
            scale_end: p.float("scale_end"),
            twist: p.float("twist"),
            frame: Frame::Transport(if length(up) > 1e-6 { up } else { [0.0, 1.0, 0.0] }),
            caps: p.bool("caps"),
            smooth_cos,
        };
        Ok(Geometry::from_mesh(sweep(&spec)?))
    }
}

operator!("geometry.sweep", GeometryNode<Sweep>);

#[cfg(test)]
mod tests {
    use super::super::geometry_extrude::tests::{assert_sound, bounds, inward_triangles};
    use super::*;

    fn spec<'a>(path: &'a [V3], profile: &'a [P2], closed_path: bool) -> SweepSpec<'a> {
        SweepSpec {
            path,
            closed_path,
            profile,
            closed_profile: true,
            scale_start: 1.0,
            scale_end: 1.0,
            twist: 0.0,
            frame: Frame::Transport([0.0, 1.0, 0.0]),
            caps: true,
            smooth_cos: -1.0,
        }
    }

    #[test]
    fn straight_tube_has_the_expected_counts_and_bounds() {
        let path = [[0.0, 0.0, 0.0], [0.0, 0.0, 2.0], [0.0, 0.0, 4.0]];
        let profile = circle_profile(0.5, 8);
        let m = sweep(&spec(&path, &profile, false)).unwrap();
        assert_sound(&m);
        // 3 rings of 9 (seam), and two caps of 8.
        assert_eq!(m.vertices.len(), 3 * 9 + 2 * 8);
        let (lo, hi) = bounds(&m);
        assert!((lo[2]).abs() < 1e-5 && (hi[2] - 4.0).abs() < 1e-5);
        assert!((hi[0] - 0.5).abs() < 1e-4 && (lo[1] + 0.5).abs() < 1e-4);
        assert_eq!(inward_triangles(&m), 0);
    }

    #[test]
    fn closed_loop_is_a_torus_without_caps() {
        let path: Vec<V3> = (0..16).map(|i| {
            let a = std::f32::consts::TAU * i as f32 / 16.0;
            [2.0 * a.cos(), 0.0, 2.0 * a.sin()]
        }).collect();
        let profile = circle_profile(0.25, 6);
        let m = sweep(&spec(&path, &profile, true)).unwrap();
        assert_sound(&m);
        assert_eq!(m.vertices.len(), 17 * 7);
        let (lo, hi) = bounds(&m);
        assert!((hi[0] - 2.25).abs() < 0.02 && (lo[0] + 2.25).abs() < 0.02);
        assert!((hi[1] - 0.25 * 60f32.to_radians().sin()).abs() < 1e-3);
        assert_eq!(inward_triangles(&m), 0);
    }

    #[test]
    fn open_profile_is_a_double_sided_ribbon() {
        let path = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]];
        let profile = [[-0.1, 0.0], [0.1, 0.0]];
        let mut s = spec(&path, &profile, false);
        s.closed_profile = false;
        s.frame = Frame::Facing([0.0, 0.0, 1.0]);
        let m = sweep(&s).unwrap();
        assert_sound(&m);
        assert_eq!(m.vertices.len(), 2 * 3 * 2);
        assert_eq!(inward_triangles(&m), 0);
        let (lo, hi) = bounds(&m);
        assert!((hi[1] - 0.1).abs() < 1e-5 && (lo[1] + 0.1).abs() < 1e-5 && hi[2].abs() < 1e-6);
        // Front side faces +Z.
        assert!(m.vertices[..6].iter().all(|v| v.normal[2] > 0.99));
    }

    #[test]
    fn taper_and_twist_keep_the_normals_unit() {
        let path: Vec<V3> = (0..40).map(|i| {
            let a = 0.4 * i as f32;
            [a.cos(), 0.05 * i as f32, a.sin()]
        }).collect();
        let profile = [[-0.1, -0.1], [0.1, -0.1], [0.1, 0.1], [-0.1, 0.1]];
        let mut s = spec(&path, &profile, false);
        s.scale_end = 0.0;
        s.twist = 360.0;
        let m = sweep(&s).unwrap();
        assert_sound(&m);
    }

    #[test]
    fn degenerate_inputs_are_errors() {
        let profile = circle_profile(0.5, 6);
        assert!(sweep(&spec(&[[0.0; 3]], &profile, false)).is_err());
    }

    /// Renders `node` (emissive white on a blue background, 3D render node) and tells whether
    /// something white appears.
    fn renders_something(e: &mut crate::Engine, g: &mut projekt_graph::History, node: projekt_graph::NodeId, distance: f32) -> bool {
        use crate::tests::*;
        use projekt_graph::ParamValue;
        let m = add_node(g, "geometry.material");
        link(g, node, m, "geometry");
        param(g, m, "color", ParamValue::Color([0.0, 0.0, 0.0, 1.0]));
        param(g, m, "emission_color", ParamValue::Color([1.0, 1.0, 1.0, 1.0]));
        param(g, m, "emission_intensity", ParamValue::Float(1.0));
        let r = add_node(g, "texture.render3d");
        for (k, v) in [("default_lighting", ParamValue::Bool(false)), ("halo", ParamValue::Float(0.0)), ("msaa", ParamValue::Int(0)), ("azimuth", ParamValue::Float(0.0)), ("elevation", ParamValue::Float(0.0)), ("distance", ParamValue::Float(distance)), ("background", ParamValue::Color([0.0, 0.0, 1.0, 1.0]))] {
            param(g, r, k, v);
        }
        link(g, m, r, "object1");
        e.evaluate(g.graph(), 0.0, &[r]).unwrap();
        assert_eq!(e.error(node), None);
        assert_eq!(e.error(r), None);
        e.read_rgba8(r).unwrap().pixels().any(|p| p.0[0] > 200 && p.0[1] > 200)
    }

    #[test]
    fn every_curve_geometry_is_visible_in_a_3d_render() {
        use crate::tests::*;
        use projekt_graph::ParamValue;
        let Some(mut e) = engine() else { return };
        e.set_resolution(96, 96);
        let mut g = projekt_graph::History::new(projekt_graph::Graph::new());

        let line = add_node(&mut g, "geometry.line");
        param(&mut g, line, "render", ParamValue::Int(1));
        param(&mut g, line, "width", ParamValue::Float(0.3));
        assert!(renders_something(&mut e, &mut g, line, 4.0), "tube line");

        let circle = add_node(&mut g, "geometry.circle");
        param(&mut g, circle, "render", ParamValue::Int(0));
        assert!(renders_something(&mut e, &mut g, circle, 4.0), "filled circle");

        // A spring: helix swept by a small circle.
        let helix = add_node(&mut g, "geometry.circle");
        param(&mut g, helix, "render", ParamValue::Int(2));
        param(&mut g, helix, "sweep_angle", ParamValue::Float(1080.0));
        param(&mut g, helix, "segments", ParamValue::Int(96));
        param(&mut g, helix, "rise", ParamValue::Float(1.5));
        let spring = add_node(&mut g, "geometry.sweep");
        link(&mut g, helix, spring, "path");
        assert!(renders_something(&mut e, &mut g, spring, 6.0), "spring");
        assert!(e.geometry(spring).unwrap().vertex_count() > 1000);

        let disc = add_node(&mut g, "geometry.circle");
        let solid = add_node(&mut g, "geometry.extrude");
        link(&mut g, disc, solid, "shape");
        param(&mut g, solid, "bevel", ParamValue::Float(0.1));
        assert!(renders_something(&mut e, &mut g, solid, 5.0), "extruded circle");

        let text = add_node(&mut g, "geometry.text");
        param(&mut g, text, "text", ParamValue::Text("Été à Noël".into()));
        assert!(renders_something(&mut e, &mut g, text, 7.0), "3D text with accents");

        // The outline of a text extruded again: shapes flow from node to node.
        let again = add_node(&mut g, "geometry.extrude");
        link(&mut g, text, again, "shape");
        e.evaluate(g.graph(), 0.0, &[again]).unwrap();
        assert_eq!(e.error(again), None);

        // A line has no closed contour to extrude: an error of the node, not a crash.
        let bad = add_node(&mut g, "geometry.extrude");
        link(&mut g, line, bad, "shape");
        e.evaluate(g.graph(), 0.0, &[bad]).unwrap();
        assert!(e.error(bad).is_some());
    }
}
