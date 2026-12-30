//! `geometry.instances`: copies the input geometry onto a grid, a circle, a sphere,
//! random positions, orbits or the points of another geometry. The mesh stays shared: only the
//! matrices, colors, time offsets and free values of the instances are computed (and put in a
//! GPU instance buffer).
//!
//! Each copy `i` has a time offset (`i * time_step`, with channel `i` of the `times` input
//! added, and the chosen datum of its point) and a free value (`value`, with channel `i` of
//! `values` added, and the datum of its point). Channels are taken in their order and cycle when
//! there are fewer of them than copies. The offset shifts the instant of an orbit; material shaders read
//! both (`s.instance_time`, `s.instance_value`). Composing adds them.
//!
//! The copies compose with the input's instances (one copy of each input instance
//! at each placement), which makes it possible to stack Instances.
//!
//! Orbits: copy `i` turns at `radius + i * radius_step` around Y, at a speed
//! `speed * (radius_i / radius)^(-speed_law)` (1.5: Kepler's third law, distant
//! orbits are slower), with its own starting phase and tilt, drawn
//! from the seed. In "Pendulum" motion, the copy swings by `amplitude` degrees around the
//! vertical, at the end of a string of length `radius_i`, in a plane rotated by a random angle
//! (up to `tilt`) around Y. The node then depends on time.

use std::f32::consts::TAU;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use super::geometry_common::{GeometryNode, Producer};
use crate::particles3d::MAX_COPIED_PARTICLES;
use crate::geometry::{Geometry, MAX_INSTANCES, Instance, apply3, cofactors, scale, rotation_x, rotation_y, transform_point, translation};
use crate::render3d::{Mat4, multiply};
use crate::{Context, Params, operator};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Layout {
    Grid,
    Circle,
    Sphere,
    Random,
    Orbits,
    Points,
}

/// Datum of a point added to the value or the time offset of its copy.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum PointData {
    #[default]
    None,
    U,
    V,
    Red,
    Green,
    Blue,
    Alpha,
}

impl PointData {
    fn from_choice(i: i32) -> Self {
        [Self::None, Self::U, Self::V, Self::Red, Self::Green, Self::Blue, Self::Alpha]
            .get(usize::try_from(i).unwrap_or(0))
            .copied()
            .unwrap_or_default()
    }

    fn read(self, p: &Point) -> f32 {
        match self {
            Self::None => 0.0,
            Self::U => p.uv[0],
            Self::V => p.uv[1],
            Self::Red => p.color[0],
            Self::Green => p.color[1],
            Self::Blue => p.color[2],
            Self::Alpha => p.color[3],
        }
    }
}

/// A point of the `points` input, in the space of that geometry (its instances applied).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Point {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    /// Time offset and value of the instance the point comes from.
    pub time: f32,
    pub value: f32,
}

/// What feeds the copies besides the settings: the channels and the points.
#[derive(Debug, Default)]
pub(crate) struct Feeds {
    pub times: Vec<f32>,
    pub values: Vec<f32>,
    pub points: Vec<Point>,
}

/// One point per vertex and per instance of `g`.
fn points_of(g: &Geometry) -> Vec<Point> {
    let colors = g.mesh.vertex_colors();
    let mut out = Vec::with_capacity(g.mesh.vertices.len() * g.instances.len());
    for instance in g.instances.iter() {
        let normals = cofactors(&instance.matrix);
        out.extend(g.mesh.vertices.iter().enumerate().map(|(i, v)| {
            let c = colors.map_or([1.0; 4], |c| c[i]);
            Point {
                position: transform_point(&instance.matrix, v.position),
                normal: apply3(&normals, v.normal),
                uv: v.uv,
                color: std::array::from_fn(|k| c[k] * instance.color[k]),
                time: instance.time,
                value: instance.value,
            }
        }));
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Settings {
    pub layout: Layout,
    pub count: u32,
    pub grid: [u32; 3],
    pub spacing: f32,
    pub radius: f32,
    pub seed: u32,
    pub scale: f32,
    pub scale_variation: f32,
    pub toward_center: bool,
    pub color: [f32; 4],
    pub end_color: [f32; 4],
    pub pendulum: bool,
    pub radius_step: f32,
    pub speed: f32,
    pub speed_law: f32,
    pub tilt: f32,
    pub amplitude: f32,
    pub time_step: f32,
    pub value: f32,
    pub point_value: PointData,
    pub point_time: PointData,
    pub point_color: bool,
    pub point_normal: bool,
}

impl Settings {
    fn from_params(p: &Params<'_>) -> Self {
        let n = |id: &str| p.int(id).max(1) as u32;
        Self {
            layout: match p.int("layout") {
                1 => Layout::Circle,
                2 => Layout::Sphere,
                3 => Layout::Random,
                4 => Layout::Orbits,
                5 => Layout::Points,
                _ => Layout::Grid,
            },
            count: n("count"),
            grid: [n("grid_x"), n("grid_y"), n("grid_z")],
            spacing: p.float("spacing"),
            radius: p.float("radius"),
            seed: p.int("seed").max(0) as u32,
            scale: p.float("scale"),
            scale_variation: p.float("scale_variation"),
            toward_center: p.bool("orientation"),
            color: p.color("color"),
            end_color: p.color("end_color"),
            pendulum: p.int("motion") == 1,
            radius_step: p.float("radius_step"),
            speed: p.float("speed"),
            speed_law: p.float("speed_law"),
            tilt: p.float("tilt"),
            amplitude: p.float("amplitude"),
            time_step: p.float("time_step"),
            value: p.float("value"),
            point_value: PointData::from_choice(p.int("point_value")),
            point_time: PointData::from_choice(p.int("point_time")),
            point_color: p.bool("point_color"),
            point_normal: p.bool("point_normal"),
        }
    }

    /// Number of placements produced.
    pub fn total(&self, feeds: &Feeds) -> usize {
        match self.layout {
            Layout::Grid => self.grid.iter().map(|&g| g as usize).product(),
            Layout::Points => feeds.points.len(),
            _ => self.count as usize,
        }
    }
}

/// Pseudo-random number in [0, 1) for (seed, copy, use): same sequence on every computation.
fn random(seed: u32, i: u32, k: u32) -> f32 {
    let mut h = seed.wrapping_mul(0x9e37_79b9) ^ i.wrapping_mul(0x85eb_ca6b) ^ k.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^= h >> 16;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// Rotation that turns +Z toward the center (the origin) from `p` (yaw then pitch).
fn toward_center(p: [f32; 3]) -> Mat4 {
    facing([-p[0], -p[1], -p[2]])
}

/// Rotation that turns +Z toward the direction `p` (yaw then pitch), identity if it is zero.
fn facing(p: [f32; 3]) -> Mat4 {
    let length = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
    if length < 1e-9 {
        return crate::render3d::identity();
    }
    let d = [p[0] / length, p[1] / length, p[2] / length];
    let yaw = d[0].atan2(d[2]).to_degrees();
    let pitch = -d[1].clamp(-1.0, 1.0).asin().to_degrees();
    multiply(&rotation_y(yaw), &rotation_x(pitch))
}

/// The requested placements, at instant `time` (seconds; only matters for orbits, which each
/// copy sees shifted by its time offset).
pub(crate) fn placements(r: &Settings, time: f32, feeds: &Feeds) -> Vec<Instance> {
    let total = r.total(feeds).min(MAX_INSTANCES);
    let mut output = Vec::with_capacity(total);
    let n = total as f32;
    for i in 0..total as u32 {
        let t = if total > 1 { i as f32 / (n - 1.0) } else { 0.0 };
        let point = (r.layout == Layout::Points).then(|| &feeds.points[i as usize]);
        let channel = |c: &[f32]| if c.is_empty() { 0.0 } else { c[i as usize % c.len()] };
        let offset = i as f32 * r.time_step + channel(&feeds.times) + point.map_or(0.0, |p| p.time + r.point_time.read(p));
        let value = r.value + channel(&feeds.values) + point.map_or(0.0, |p| p.value + r.point_value.read(p));
        let position: [f32; 3] = match r.layout {
            Layout::Points => point.map_or([0.0; 3], |p| p.position),
            Layout::Grid => {
                let [nx, ny, nz] = r.grid;
                let (ix, iy, iz) = (i % nx, (i / nx) % ny, i / (nx * ny));
                let center = |k: u32, n: u32| (k as f32 - (n as f32 - 1.0) / 2.0) * r.spacing;
                [center(ix, nx), center(iy, ny), center(iz, nz)]
            }
            Layout::Circle => {
                let a = TAU * i as f32 / n;
                [r.radius * a.cos(), 0.0, r.radius * a.sin()]
            }
            Layout::Sphere => {
                                // Fibonacci spiral: points evenly distributed on the sphere.
                let y = 1.0 - 2.0 * (i as f32 + 0.5) / n;
                let ring = (1.0 - y * y).max(0.0).sqrt();
                let a = i as f32 * 2.399_963_1;
                [r.radius * ring * a.cos(), r.radius * y, r.radius * ring * a.sin()]
            }
            Layout::Random => {
                std::array::from_fn(|k| (random(r.seed, i, k as u32) * 2.0 - 1.0) * r.radius)
            }
            Layout::Orbits => {
                let radius = r.radius + r.radius_step * i as f32;
                let ratio = (radius / r.radius.max(1e-3)).max(1e-3);
                let speed = r.speed * ratio.powf(-r.speed_law);
                let phase = random(r.seed, i, 0) * TAU;
                let angle = phase + (speed * (time + offset)).to_radians();
                let incl = random(r.seed, i, 1) * r.tilt;
                if r.pendulum {
                    let theta = r.amplitude.to_radians() * angle.sin();
                    let local = [radius * theta.sin(), -radius * theta.cos(), 0.0];
                    let plane = rotation_y(incl);
                    crate::geometry::transform_point(&plane, local)
                } else {
                    let plane = multiply(&rotation_y(random(r.seed, i, 2) * 360.0), &rotation_x(incl));
                    crate::geometry::transform_point(&plane, [radius * angle.cos(), 0.0, radius * angle.sin()])
                }
            }
        };
        let base = match point {
            Some(p) if r.point_normal => facing(p.normal),
            _ if r.toward_center => toward_center(position),
            _ => crate::render3d::identity(),
        };
        let e = (r.scale * (1.0 + r.scale_variation * (random(r.seed, i, 3) * 2.0 - 1.0))).max(0.0);
        let matrix = multiply(&translation(position), &multiply(&base, &scale([e, e, e])));
        let tint = point.filter(|_| r.point_color).map_or([1.0; 4], |p| p.color);
        let color = std::array::from_fn(|k| (r.color[k] + (r.end_color[k] - r.color[k]) * t) * tint[k]);
        output.push(Instance { matrix, color, time: offset, value });
    }
    output
}

#[derive(Default)]
struct Instances;

impl Producer for Instances {
    const INPUTS: &'static [&'static str] = &["input", "points"];
    const PARTICLE_INPUTS: &'static [&'static str] = &["input"];

    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let input = ctx.geometry_deferred("input").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
        let r = Settings::from_params(&ctx.params);
        let values = |port: &str| ctx.channels(port).iter().map(|(_, v)| if v.is_finite() { *v } else { 0.0 }).collect();
        let mut feeds = Feeds { times: values("times"), values: values("values"), points: Vec::new() };
        if r.layout == Layout::Points {
            let source = ctx.geometry("points").ok_or_else(|| projekt_i18n::t!("engine.geometry.instances_without_points"))?;
            // Checked before the points are listed.
            let count = source.vertex_count().saturating_mul(source.instance_count());
            if count > MAX_INSTANCES {
                return Err(projekt_i18n::t!("engine.geometry.too_many_instances", count = count, max = MAX_INSTANCES));
            }
            feeds.points = points_of(source);
        }
        let total = r.total(&feeds).saturating_mul(input.instances.len());
        if total > MAX_INSTANCES {
            return Err(projekt_i18n::t!("engine.geometry.too_many_instances", count = total, max = MAX_INSTANCES));
        }
        if let Some(p) = &input.particles {
            let count = total.saturating_mul(p.capacity as usize);
            if total > 1 && count > MAX_COPIED_PARTICLES {
                return Err(projekt_i18n::t!("engine.particles3d.too_many_copied", count = count, max = MAX_COPIED_PARTICLES));
            }
        }
        let mut instances = Vec::with_capacity(total);
        for new_instance in placements(&r, ctx.time, &feeds) {
            for old_instance in input.instances.iter() {
                instances.push(Instance {
                    matrix: multiply(&new_instance.matrix, &old_instance.matrix),
                    color: std::array::from_fn(|k| new_instance.color[k] * old_instance.color[k]),
                    time: new_instance.time + old_instance.time,
                    value: new_instance.value + old_instance.value,
                });
            }
        }
        Ok(Geometry::with_instances(Rc::clone(&input.mesh), instances).inheriting_from(input).baking_from(input))
    }

    /// Orbits advance with time; the channels move the offsets and the values; the other
    /// layouts are fixed.
    /// The animated layout moves the copies with time.
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        params.int("layout") == 4
    }

    fn key(&self, ctx: &Context<'_>) -> u64 {
        let mut h = DefaultHasher::new();
        if ctx.params.int("layout") == 4 {
            ctx.time.to_bits().hash(&mut h);
        }
        for port in ["times", "values"] {
            ctx.channels(port).len().hash(&mut h);
            for (_, v) in ctx.channels(port) {
                v.to_bits().hash(&mut h);
            }
        }
        h.finish()
    }
}

operator!("geometry.instances", GeometryNode<Instances>);

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::geometry_common::tests::*;
    use crate::geometry::transform_point;
    use crate::tests::*;
    use projekt_graph::ParamValue;
    use std::rc::Rc;

    fn settings(layout: Layout) -> Settings {
        Settings {
            layout,
            count: 12,
            grid: [4, 1, 4],
            spacing: 2.0,
            radius: 3.0,
            seed: 7,
            scale: 1.0,
            scale_variation: 0.0,
            toward_center: false,
            color: [1.0; 4],
            end_color: [1.0; 4],
            pendulum: false,
            radius_step: 1.0,
            speed: 30.0,
            speed_law: 1.5,
            tilt: 0.0,
            amplitude: 45.0,
            time_step: 0.0,
            value: 0.0,
            point_value: PointData::None,
            point_time: PointData::None,
            point_color: true,
            point_normal: false,
        }
    }

    fn position(i: &Instance) -> [f32; 3] {
        transform_point(&i.matrix, [0.0; 3])
    }

    fn norm(p: [f32; 3]) -> f32 {
        (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt()
    }

    #[test]
    fn the_grid_is_centered_and_has_the_right_number_of_copies() {
        let v = placements(&settings(Layout::Grid), 0.0, &Feeds::default());
        assert_eq!(v.len(), 16);
        let sum = v.iter().fold([0.0; 3], |s, i| {
            let p = position(i);
            [s[0] + p[0], s[1] + p[1], s[2] + p[2]]
        });
        assert!(norm(sum) < 1e-4, "grid centered on the origin: {sum:?}");
        assert!((position(&v[1])[0] - position(&v[0])[0] - 2.0).abs() < 1e-5);
    }

    #[test]
    fn circle_and_sphere_respect_the_radius() {
        for d in [Layout::Circle, Layout::Sphere] {
            let v = placements(&settings(d), 0.0, &Feeds::default());
            assert_eq!(v.len(), 12);
            assert!(v.iter().all(|i| (norm(position(i)) - 3.0).abs() < 1e-4), "{d:?}");
        }
                // The circle stays in the XZ plane.
        assert!(placements(&settings(Layout::Circle), 0.0, &Feeds::default()).iter().all(|i| position(i)[1] == 0.0));
    }

    #[test]
    fn random_is_bounded_and_reproducible() {
        let r = settings(Layout::Random);
        let (a, b) = (placements(&r, 0.0, &Feeds::default()), placements(&r, 5.0, &Feeds::default()));
        assert_eq!(a, b, "same seed, same result, whatever the time");
        assert!(a.iter().all(|i| position(i).iter().all(|c| c.abs() <= 3.0)));
        let other = placements(&Settings { seed: 8, ..r }, 0.0, &Feeds::default());
        assert_ne!(a, other);
    }

    #[test]
    fn orbits_have_a_radius_per_copy_and_turn_with_time() {
        let r = settings(Layout::Orbits);
        let (t0, t1) = (placements(&r, 0.0, &Feeds::default()), placements(&r, 2.0, &Feeds::default()));
        for (i, (a, b)) in t0.iter().zip(&t1).enumerate() {
            let expected = 3.0 + i as f32;
            assert!((norm(position(a)) - expected).abs() < 1e-4);
            assert!((norm(position(b)) - expected).abs() < 1e-4);
            assert_ne!(position(a), position(b), "copy {i} must have moved");
        }
                // Further out, slower (Kepler): copy 0 moves faster than the last one.
        let angle = |a: [f32; 3], b: [f32; 3]| (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]) / (norm(a) * norm(b));
        let (p0, q0) = (position(&t0[0]), position(&t1[0]));
        let (p11, q11) = (position(&t0[11]), position(&t1[11]));
        assert!(angle(p0, q0) < angle(p11, q11));
    }

    #[test]
    fn tilt_takes_the_orbits_out_of_the_plane() {
        let r = Settings { tilt: 60.0, ..settings(Layout::Orbits) };
        let v = placements(&r, 1.0, &Feeds::default());
        assert!(v.iter().any(|i| position(i)[1].abs() > 0.1));
        assert!(v.iter().all(|i| (norm(position(i)) - 3.0).abs() < 12.0));
    }

    #[test]
    fn the_pendulum_swings_below_its_pivot_at_constant_length() {
        let r = Settings { pendulum: true, radius_step: 0.0, ..settings(Layout::Orbits) };
        for t in [0.0, 1.0, 2.5] {
            for i in placements(&r, t, &Feeds::default()) {
                let p = position(&i);
                assert!((norm(p) - 3.0).abs() < 1e-4);
                assert!(p[1] < 0.0, "the pendulum stays below its pivot: {p:?}");
            }
        }
    }

    #[test]
    fn color_goes_from_the_first_to_the_last_copy() {
        let r = Settings { color: [1.0, 0.0, 0.0, 1.0], end_color: [0.0, 0.0, 1.0, 1.0], ..settings(Layout::Circle) };
        let v = placements(&r, 0.0, &Feeds::default());
        assert_eq!(v[0].color, [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(v[11].color, [0.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn turning_toward_the_center_points_z_at_the_origin() {
        let r = Settings { toward_center: true, ..settings(Layout::Sphere) };
        for i in placements(&r, 0.0, &Feeds::default()) {
            let p = position(&i);
                        // The image of the +Z vector (direction, no translation) points toward the center.
            let z = [i.matrix[2][0], i.matrix[2][1], i.matrix[2][2]];
            let cos = -(z[0] * p[0] + z[1] * p[1] + z[2] * p[2]) / (norm(z) * norm(p));
            assert!(cos > 0.999, "cos = {cos}");
        }
    }

    #[test]
    fn the_node_copies_the_geometry_and_composes_with_the_input_instances() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let sphere = add_node(&mut g, "geometry.sphere");
        let a = add_node(&mut g, "geometry.instances");
        link(&mut g, sphere, a, "input");
        param(&mut g, a, "grid_x", ParamValue::Int(3));
        param(&mut g, a, "grid_z", ParamValue::Int(2));
        let b = add_node(&mut g, "geometry.instances");
        link(&mut g, a, b, "input");
        param(&mut g, b, "layout", ParamValue::Int(1));
        param(&mut g, b, "count", ParamValue::Int(5));
        e.evaluate(g.graph(), 0.0, &[b]).unwrap();
        assert_eq!(e.error(a), None);
        assert_eq!(e.error(b), None);
        let (ga, gb, gs) = (e.geometry(a).unwrap(), e.geometry(b).unwrap(), e.geometry(sphere).unwrap());
        assert_eq!(ga.instance_count(), 6);
        assert_eq!(gb.instance_count(), 30);
        assert!(Rc::ptr_eq(&gs.mesh, &gb.mesh), "a single mesh for all the copies");
        assert!(preview_drawn(&e, b));
    }

    #[test]
    fn an_excessive_number_of_instances_is_refused() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let sphere = add_node(&mut g, "geometry.sphere");
        let a = add_node(&mut g, "geometry.instances");
        link(&mut g, sphere, a, "input");
        for p in ["grid_x", "grid_z"] {
            param(&mut g, a, p, ParamValue::Int(200));
        }
        param(&mut g, a, "grid_y", ParamValue::Int(200));
        e.evaluate(g.graph(), 0.0, &[a]).unwrap();
        assert!(e.error(a).is_some_and(|m| m.contains("trop d'instances")));
    }

    #[test]
    fn orbits_are_recomputed_with_time_and_the_others_are_not() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let sphere = add_node(&mut g, "geometry.sphere");
        let a = add_node(&mut g, "geometry.instances");
        link(&mut g, sphere, a, "input");
        e.evaluate(g.graph(), 0.0, &[a]).unwrap();
        let before = e.geometry(a).unwrap().clone();
        e.evaluate(g.graph(), 1.0, &[a]).unwrap();
        assert!(Rc::ptr_eq(&before, e.geometry(a).unwrap()), "grid: geometry cached");
        param(&mut g, a, "layout", ParamValue::Int(4));
        e.evaluate(g.graph(), 1.0, &[a]).unwrap();
        let t1 = e.geometry(a).unwrap().clone();
        e.evaluate(g.graph(), 2.0, &[a]).unwrap();
        assert!(!Rc::ptr_eq(&t1, e.geometry(a).unwrap()), "orbits: new geometry at each instant");
        assert_ne!(t1.instances[1], e.geometry(a).unwrap().instances[1]);
    }

    #[test]
    fn each_copy_has_its_time_offset_and_value_from_the_settings_and_the_channels() {
        let r = Settings { time_step: 0.5, value: 10.0, ..settings(Layout::Circle) };
        let feeds = Feeds { times: vec![100.0], values: vec![1.0, 2.0, 3.0], points: Vec::new() };
        let v = placements(&r, 0.0, &feeds);
        assert_eq!((v[0].time, v[1].time, v[4].time), (100.0, 100.5, 102.0), "a single channel serves every copy");
        assert_eq!((v[0].value, v[2].value, v[3].value), (11.0, 13.0, 11.0), "channels cycle");
    }

    #[test]
    fn the_time_offset_shifts_the_orbit_of_its_copy() {
        let r = settings(Layout::Orbits);
        let shifted = placements(&r, 0.0, &Feeds { times: vec![2.0], ..Feeds::default() });
        let later = placements(&r, 2.0, &Feeds::default());
        assert_eq!(position(&shifted[3]), position(&later[3]));
    }

    #[test]
    fn the_points_layout_puts_a_copy_on_each_point_with_its_data() {
        let point = |x: f32, u: f32| Point {
            position: [x, 2.0, 3.0],
            normal: [1.0, 0.0, 0.0],
            uv: [u, 0.25],
            color: [0.5, 1.0, 1.0, 1.0],
            time: 0.0,
            value: 1.0,
        };
        let r = Settings { point_value: PointData::U, point_time: PointData::V, point_normal: true, ..settings(Layout::Points) };
        let v = placements(&r, 0.0, &Feeds { points: vec![point(-4.0, 0.0), point(7.0, 5.0)], ..Feeds::default() });
        assert_eq!(v.len(), 2);
        assert_eq!(position(&v[1]), [7.0, 2.0, 3.0]);
        assert_eq!((v[1].value, v[1].time), (6.0, 0.25));
        assert_eq!(v[1].color, [0.5, 1.0, 1.0, 1.0]);
        assert!((v[1].matrix[2][0] - 1.0).abs() < 1e-5, "+Z follows the normal: {:?}", v[1].matrix[2]);
    }

    #[test]
    fn the_node_places_copies_on_points_and_follows_the_channels() {
        let Some(mut e) = engine() else { return };
        let mut g = new_history();
        let cube = add_node(&mut g, "geometry.cube");
        let line = add_node(&mut g, "geometry.sphere");
        let a = add_node(&mut g, "geometry.instances");
        link(&mut g, cube, a, "input");
        param(&mut g, a, "layout", ParamValue::Int(5));
        e.evaluate(g.graph(), 0.0, &[a]).unwrap();
        assert!(e.error(a).is_some(), "no points linked");
        link(&mut g, line, a, "points");
        let lfo = add_node(&mut g, "value.lfo");
        g.apply(projekt_graph::Command::Connect { from: (lfo, "output".into()), to: (a, "values".into()) }).unwrap();
        e.evaluate(g.graph(), 0.0, &[a]).unwrap();
        assert_eq!(e.error(a), None);
        let before = e.geometry(a).unwrap().clone();
        assert_eq!(before.instance_count(), e.geometry(line).unwrap().vertex_count());
        e.evaluate(g.graph(), 0.3, &[a]).unwrap();
        assert_ne!(before.instances[0].value, e.geometry(a).unwrap().instances[0].value);
    }
}
