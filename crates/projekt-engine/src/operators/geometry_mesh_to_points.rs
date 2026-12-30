//! `geometry.mesh_to_points`: turns a surface into a point cloud by uniform, area weighted
//! random sampling of its triangles (all instances included).
//!
//! The color of a sampled point comes from the mesh texture at the sampled `uv` (read on the
//! CPU image, bilinear and clamped like the renderer, without color space conversion so that
//! the points look like the surface), else from the interpolated vertex colors, else white; in
//! all cases it is multiplied by the color of the sampled instance, as the renderer does. The
//! instances are baked into the points: the output has a single identity instance and no
//! texture. The points keep the surface normal (they are lit like the surface), and may be
//! jittered along it.
//!
//! A point cloud passes through unchanged. Gaussian splats become colored points at their
//! centers (zero normal: unlit), their opacity giving the alpha; they come after the other
//! points.
//!
//! Everything is deterministic: point `i` only depends on the seed, `i` and the input, so
//! raising the count only adds points.

use std::rc::Rc;

use super::geometry_common::{GeometryNode, Producer};
use crate::geometry::{Geometry, Instance, MAX_VERTICES, Mesh, Rgba8Image, Vertex, transform_point};
use crate::points::{parallel_map, point_hash, point_random};
use crate::render3d::Mat4;
use crate::splats::SplatCloud;
use crate::{Context, operator};

/// Above this number of (instance, triangle) pairs, the areas of the instances are estimated
/// from their volume scale instead of being measured triangle by triangle.
const MAX_EXACT_PAIRS: usize = 4_000_000;

/// Random numbers drawn per point.
const DRAWS: u64 = 5;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Sampling {
    /// Points sampled on the triangles.
    pub count: usize,
    pub seed: u64,
    /// Maximal offset off the surface, along the normal, on both sides.
    pub jitter: f32,
}

pub(crate) fn mesh_to_points(g: &Geometry, s: Sampling) -> Result<Geometry, String> {
    let has_triangles = g.mesh.triangle_count() > 0;
    // Points already (a cloud, or GPU particles).
    if !has_triangles && g.splat_count() == 0 {
        let mut out = Geometry::with_instances(g.mesh.clone(), g.instances.clone()).inheriting_from(g);
        out.shape = g.shape.clone();
        return Ok(out);
    }
    // With triangles the instances are baked; otherwise they stay and place the points.
    let copies = if has_triangles { g.instances.len() } else { 1 };
    let sampled = if has_triangles { s.count } else { g.vertex_count() };
    let total = sampled.saturating_add(g.splat_count().saturating_mul(copies));
    if total > MAX_VERTICES {
        return Err(projekt_i18n::t!("engine.geometry.too_many_vertices", max = MAX_VERTICES));
    }

    let (mut vertices, mut colors) = if has_triangles { sample_surface(g, s) } else { cloud_points(&g.mesh) };
    if let Some(splats) = g.splats.as_deref() {
        vertices.reserve(total - vertices.len());
        colors.reserve(total - colors.len());
        if has_triangles {
            for instance in g.instances.iter() {
                append_centers(splats, Some(instance), &mut vertices, &mut colors);
            }
        } else {
            append_centers(splats, None, &mut vertices, &mut colors);
        }
    }

    let instances: Rc<[Instance]> = if has_triangles { [Instance::identity()].into() } else { g.instances.clone() };
    let mut out = Geometry::with_instances(Rc::new(Mesh::points(vertices, Some(colors))), instances).inheriting_from(g);
    out.splats = None;
    Ok(out)
}

/// The vertices of a point cloud with their colors, the texture (if any) baked into them.
fn cloud_points(mesh: &Mesh) -> (Vec<Vertex>, Vec<[f32; 4]>) {
    let vertex_colors = mesh.vertex_colors();
    let texture = mesh.texture.as_deref().filter(|t| t.width() > 0 && t.height() > 0);
    let colors = parallel_map(&mesh.vertices, |i, v| {
        let c = vertex_colors.map_or([1.0; 4], |c| c[i]);
        texture.map_or(c, |t| multiply_colors(c, sample_texture(t, v.uv)))
    });
    (mesh.vertices.clone(), colors)
}

/// One unlit point per splat center.
fn append_centers(splats: &SplatCloud, instance: Option<&Instance>, vertices: &mut Vec<Vertex>, colors: &mut Vec<[f32; 4]>) {
    vertices.extend(parallel_map(&splats.positions, |_, &p| {
        let position = instance.map_or(p, |i| transform_point(&i.matrix, p));
        Vertex { position, normal: [0.0; 3], uv: [0.0; 2] }
    }));
    let tint = instance.map_or([1.0; 4], |i| i.color);
    // `parallel_map` needs a slice with one item per splat; only the index is used.
    colors.extend(parallel_map(&splats.opacities, |i, &opacity| {
        let c = splats.linear_color(i);
        multiply_colors([c[0], c[1], c[2], opacity], tint)
    }));
}

/// Cumulated areas, to draw a triangle (of an instance) in proportion to its area.
enum Areas {
    /// One entry per (instance, triangle) pair, in instance order, measured in object space.
    Pairs(Vec<f64>),
    /// Instances and triangles drawn separately.
    Separate { instances: Vec<f64>, triangles: Vec<f64> },
}

impl Areas {
    fn new(mesh: &Mesh, instances: &[Instance]) -> Self {
        let triangles = mesh.triangle_count();
        let corners = |t: usize| triangle(mesh.indices.as_slice(), t).map(|i| mesh.vertices[i].position);
        if instances.len().saturating_mul(triangles) <= MAX_EXACT_PAIRS {
            let pairs = instances
                .iter()
                .flat_map(|i| (0..triangles).map(move |t| area(corners(t).map(|p| transform_point(&i.matrix, p)))));
            Self::Pairs(cumulate(pairs))
        } else {
            // Exact for rotations, translations and uniform scales.
            let scales = instances.iter().map(|i| f64::from(determinant(&i.matrix)).abs().powf(2.0 / 3.0));
            Self::Separate { instances: cumulate(scales), triangles: cumulate((0..triangles).map(|t| area(corners(t)))) }
        }
    }

    fn total(&self) -> f64 {
        let last = |c: &[f64]| c.last().copied().unwrap_or(0.0);
        match self {
            Self::Pairs(c) => last(c),
            Self::Separate { instances, triangles } => last(instances) * last(triangles),
        }
    }

    /// (instance, triangle) for two uniform numbers in `[0, 1)`.
    fn pick(&self, triangle_count: usize, a: f64, b: f64) -> (usize, usize) {
        match self {
            Self::Pairs(c) => {
                let i = draw(c, a);
                (i / triangle_count, i % triangle_count)
            }
            Self::Separate { instances, triangles } => (draw(instances, b), draw(triangles, a)),
        }
    }
}

fn cumulate(values: impl Iterator<Item = f64>) -> Vec<f64> {
    let mut sum = 0.0;
    values
        .map(|v| {
            if v.is_finite() {
                sum += v;
            }
            sum
        })
        .collect()
}

/// Entry of a cumulated list for `u` in `[0, 1)`; the empty entries are never drawn.
fn draw(cumulated: &[f64], u: f64) -> usize {
    let target = u * cumulated[cumulated.len() - 1];
    cumulated.partition_point(|&c| c <= target).min(cumulated.len() - 1)
}

fn sample_surface(g: &Geometry, s: Sampling) -> (Vec<Vertex>, Vec<[f32; 4]>) {
    let mesh = &*g.mesh;
    let triangles = mesh.triangle_count();
    if g.instances.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let areas = Areas::new(mesh, &g.instances);
    if areas.total() <= 0.0 {
        return (Vec::new(), Vec::new());
    }
    // Plain slices: a `Mesh` is not `Sync`.
    let (source, indices, instances) = (mesh.vertices.as_slice(), mesh.indices.as_slice(), &g.instances[..]);
    let vertex_colors = mesh.vertex_colors();
    let texture = mesh.texture.as_deref().filter(|t| t.width() > 0 && t.height() > 0);

    // `parallel_map` needs a slice: the items are zero sized, only their index counts.
    let sampled = parallel_map(&vec![(); s.count], |i, _| {
        let base = i as u64 * DRAWS;
        let wide = |k: u64| (point_hash(s.seed, base + k) >> 11) as f64 / (1u64 << 53) as f64;
        let (instance, t) = areas.pick(triangles, wide(0), wide(1));
        let instance = &instances[instance];
        // Uniform barycentric coordinates.
        let r = point_random(s.seed, base + 2).sqrt();
        let v = point_random(s.seed, base + 3);
        let weights = [1.0 - r, r * (1.0 - v), r * v];
        let corners = triangle(indices, t);
        let blend3 = |f: &dyn Fn(usize) -> [f32; 3]| -> [f32; 3] {
            let c = corners.map(f);
            std::array::from_fn(|k| c[0][k] * weights[0] + c[1][k] * weights[1] + c[2][k] * weights[2])
        };
        let uv: [f32; 2] = std::array::from_fn(|k| (0..3).map(|c| source[corners[c]].uv[k] * weights[c]).sum());

        let mut local_normal = blend3(&|i| source[i].normal);
        if dot(local_normal, local_normal) < 1e-12 {
            let [a, b, c] = corners.map(|i| source[i].position);
            local_normal = cross(sub(b, a), sub(c, a));
        }
        let normal = transform_normal(&instance.matrix, local_normal);
        let mut position = transform_point(&instance.matrix, blend3(&|i| source[i].position));
        if s.jitter != 0.0 {
            let offset = (point_random(s.seed, base + 4) * 2.0 - 1.0) * s.jitter;
            position = std::array::from_fn(|k| position[k] + normal[k] * offset);
        }

        let color = match (texture, vertex_colors) {
            (Some(t), _) => sample_texture(t, uv),
            (None, Some(colors)) => {
                let c = corners.map(|i| colors[i]);
                std::array::from_fn(|k| c[0][k] * weights[0] + c[1][k] * weights[1] + c[2][k] * weights[2])
            }
            (None, None) => [1.0; 4],
        };
        (Vertex { position, normal, uv }, multiply_colors(color, instance.color))
    });
    sampled.into_iter().unzip()
}

/// Bilinear sample of the image at `uv` (origin top left), clamped to the edges.
fn sample_texture(image: &Rgba8Image, uv: [f32; 2]) -> [f32; 4] {
    let (w, h) = image.dimensions();
    let x = (uv[0] * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let y = (uv[1] * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (x as u32, y as u32);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let texel = |x, y| image.get_pixel(x, y).0.map(|v| f32::from(v) / 255.0);
    let (a, b, c, d) = (texel(x0, y0), texel(x1, y0), texel(x0, y1), texel(x1, y1));
    std::array::from_fn(|k| {
        let top = a[k] + (b[k] - a[k]) * fx;
        let bottom = c[k] + (d[k] - c[k]) * fx;
        top + (bottom - top) * fy
    })
}

fn multiply_colors(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|k| a[k] * b[k])
}

fn triangle(indices: &[u32], t: usize) -> [usize; 3] {
    [indices[3 * t] as usize, indices[3 * t + 1] as usize, indices[3 * t + 2] as usize]
}

fn area([a, b, c]: [[f32; 3]; 3]) -> f64 {
    let n = cross(sub(b, a), sub(c, a));
    f64::from(dot(n, n).sqrt()) * 0.5
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn columns(m: &Mat4) -> [[f32; 3]; 3] {
    std::array::from_fn(|c| [m[c][0], m[c][1], m[c][2]])
}

fn determinant(m: &Mat4) -> f32 {
    let [a, b, c] = columns(m);
    dot(a, cross(b, c))
}

/// Unit normal after the matrix (zero if it is degenerate), correct with non uniform scales and
/// mirrors.
fn transform_normal(m: &Mat4, n: [f32; 3]) -> [f32; 3] {
    let [a, b, c] = columns(m);
    let cofactors = [cross(b, c), cross(c, a), cross(a, b)];
    let sign = if determinant(m) < 0.0 { -1.0 } else { 1.0 };
    let r: [f32; 3] = std::array::from_fn(|k| sign * (cofactors[0][k] * n[0] + cofactors[1][k] * n[1] + cofactors[2][k] * n[2]));
    let length = dot(r, r).sqrt();
    if length > 1e-20 { r.map(|v| v / length) } else { [0.0; 3] }
}

#[derive(Default)]
struct MeshToPoints;

impl Producer for MeshToPoints {
    const INPUTS: &'static [&'static str] = &["input"];
    const PARTICLE_INPUTS: &'static [&'static str] = &["input"];

    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let input = ctx.geometry("input").ok_or_else(|| projekt_i18n::t!("engine.geometry.input_without_geometry"))?;
        let s = Sampling {
            count: ctx.params.int("count").max(0) as usize,
            seed: ctx.params.int("seed").max(0) as u64,
            jitter: ctx.params.float("jitter"),
        };
        mesh_to_points(input, s)
    }
}

operator!("geometry.mesh_to_points", GeometryNode<MeshToPoints>);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{cube, translation};
    use crate::tests::*;
    use projekt_graph::{Graph, History, ParamValue};

    fn vertex(x: f32, y: f32, uv: [f32; 2]) -> Vertex {
        Vertex { position: [x, y, 0.0], normal: [0.0, 0.0, 1.0], uv }
    }

    /// A unit square (x < 1) and a square of side 3 (x >= 2): areas 1 and 9.
    fn two_squares() -> Mesh {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for (x, side, u) in [(0.0, 1.0, 0.25), (2.0, 3.0, 0.75)] {
            let base = vertices.len() as u32;
            for (a, b) in [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                vertices.push(vertex(x + a * side, b * side, [u, 0.5]));
            }
            indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
        }
        Mesh::new(vertices, indices)
    }

    fn sampling(count: usize) -> Sampling {
        Sampling { count, seed: 3, jitter: 0.0 }
    }

    #[test]
    fn the_sampling_is_area_weighted_on_the_surface_and_deterministic() {
        let g = Geometry::from_mesh(two_squares());
        let out = mesh_to_points(&g, sampling(100_000)).unwrap();
        assert!(out.mesh.is_point_cloud());
        assert_eq!(out.vertex_count(), 100_000);
        let small = out.mesh.vertices.iter().filter(|v| v.position[0] <= 1.0).count();
        assert!((small as f32 / 100_000.0 - 0.1).abs() < 0.005, "{small}");
        assert!(out.mesh.vertices.iter().all(|v| v.position[2] == 0.0 && v.normal == [0.0, 0.0, 1.0]));
        // Uniform inside a square: the mean is its center.
        let big: Vec<_> = out.mesh.vertices.iter().filter(|v| v.position[0] >= 2.0).collect();
        let mean = big.iter().map(|v| v.position[1]).sum::<f32>() / big.len() as f32;
        assert!((mean - 1.5).abs() < 0.02, "{mean}");
        let again = mesh_to_points(&g, sampling(100_000)).unwrap();
        assert_eq!(out.mesh.vertices, again.mesh.vertices);
        let other = mesh_to_points(&g, Sampling { seed: 4, ..sampling(100_000) }).unwrap();
        assert_ne!(out.mesh.vertices, other.mesh.vertices);
        // Raising the count only adds points.
        let fewer = mesh_to_points(&g, sampling(1000)).unwrap();
        assert_eq!(fewer.mesh.vertices, out.mesh.vertices[..1000]);
    }

    #[test]
    fn colors_come_from_the_texture_then_the_vertices_then_the_instance() {
        let mut image = Rgba8Image::new(2, 1);
        image.put_pixel(0, 0, image::Rgba([255, 0, 0, 255]));
        image.put_pixel(1, 0, image::Rgba([0, 0, 255, 255]));
        let vertex_colors = vec![[0.0, 1.0, 0.0, 1.0]; 8];
        let textured = two_squares().with_colors(Some(vertex_colors.clone())).with_texture(Some(Rc::new(image)));
        let out = mesh_to_points(&Geometry::from_mesh(textured), sampling(500)).unwrap();
        assert!(out.mesh.texture.is_none(), "the colors are baked");
        for (i, v) in out.mesh.vertices.iter().enumerate() {
            let expected = if v.position[0] <= 1.0 { [1.0, 0.0, 0.0, 1.0] } else { [0.0, 0.0, 1.0, 1.0] };
            let c = out.mesh.color(i);
            assert!((0..4).all(|k| (c[k] - expected[k]).abs() < 1e-5), "{c:?}");
        }
        let colored = Geometry::from_mesh(two_squares().with_colors(Some(vertex_colors)));
        let out = mesh_to_points(&colored, sampling(100)).unwrap();
        let c = out.mesh.color(7);
        assert!(c[0] == 0.0 && (c[1] - 1.0).abs() < 1e-5 && c[2] == 0.0, "{c:?}");
        // Without colors: the color of the instance; the instances are baked.
        let plain = Geometry::with_instances(
            Rc::new(two_squares()),
            vec![
                Instance { matrix: translation([0.0, 0.0, 1.0]), color: [1.0, 0.0, 0.0, 1.0], ..Instance::identity() },
                Instance { matrix: translation([0.0, 0.0, 2.0]), color: [0.0, 1.0, 0.0, 1.0], ..Instance::identity() },
            ],
        );
        let out = mesh_to_points(&plain, sampling(1000)).unwrap();
        assert_eq!(out.instances[..], [Instance::identity()]);
        for (i, v) in out.mesh.vertices.iter().enumerate() {
            let expected = if v.position[2] == 1.0 { [1.0, 0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0, 1.0] };
            assert_eq!(out.mesh.color(i), expected);
        }
        let first = out.mesh.vertices.iter().filter(|v| v.position[2] == 1.0).count();
        assert!((400..600).contains(&first), "{first}");
    }

    #[test]
    fn jitter_moves_the_points_along_the_normal() {
        let g = Geometry::from_mesh(two_squares());
        let flat = mesh_to_points(&g, sampling(1000)).unwrap();
        let out = mesh_to_points(&g, Sampling { jitter: 0.1, ..sampling(1000) }).unwrap();
        for (a, b) in flat.mesh.vertices.iter().zip(&out.mesh.vertices) {
            assert_eq!(a.position[..2], b.position[..2]);
            assert!(b.position[2].abs() <= 0.1);
        }
        assert!(out.mesh.vertices.iter().any(|v| v.position[2] > 0.05));
        assert!(out.mesh.vertices.iter().any(|v| v.position[2] < -0.05));
    }

    #[test]
    fn point_clouds_pass_through_and_splats_become_their_centers() {
        let cloud = Geometry::from_mesh(Mesh::points(vec![vertex(1.0, 2.0, [0.0; 2])], None));
        let out = mesh_to_points(&cloud, sampling(50)).unwrap();
        assert!(Rc::ptr_eq(&out.mesh, &cloud.mesh));

        let mut s = SplatCloud::new(0);
        s.push([1.0, 2.0, 3.0], [0.1; 3], [1.0, 0.0, 0.0, 0.0], 0.5, [0.0; 3], &[]);
        s.set_linear_color(0, [1.0, 0.0, 0.0]);
        let out = mesh_to_points(&Geometry::from_splats(s.clone()), sampling(50)).unwrap();
        assert_eq!((out.vertex_count(), out.splat_count()), (1, 0));
        assert_eq!(out.mesh.vertices[0].position, [1.0, 2.0, 3.0]);
        let c = out.mesh.color(0);
        assert!((c[0] - 1.0).abs() < 1e-4 && c[1].abs() < 1e-4 && c[3] == 0.5, "{c:?}");

        let mixed = cloud.with_splats(Some(Rc::new(s.clone())));
        assert_eq!(mesh_to_points(&mixed, sampling(50)).unwrap().vertex_count(), 2);
        let surface = Geometry::from_mesh(two_squares()).with_splats(Some(Rc::new(s)));
        assert_eq!(mesh_to_points(&surface, sampling(50)).unwrap().vertex_count(), 51);
    }

    #[test]
    fn many_instances_are_still_weighted_by_their_size() {
        let mut instances = vec![Instance::identity(); 1000];
        instances.extend(vec![Instance { matrix: crate::geometry::scale([3.0; 3]), color: [0.0, 0.0, 0.0, 1.0], ..Instance::identity() }; 1000]);
        let mesh = cube([1.0; 3], 20);
        assert!(mesh.triangle_count() * instances.len() > MAX_EXACT_PAIRS);
        let out = mesh_to_points(&Geometry::with_instances(Rc::new(mesh), instances), sampling(20_000)).unwrap();
        let big = (0..out.vertex_count()).filter(|&i| out.mesh.color(i)[0] == 0.0).count();
        assert!((big as f32 / 20_000.0 - 0.9).abs() < 0.01, "{big}");
    }

    #[test]
    fn the_node_samples_a_cube() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let source = add_node(&mut g, "geometry.cube");
        let n = add_node(&mut g, "geometry.mesh_to_points");
        link(&mut g, source, n, "input");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.geometry(n).unwrap().vertex_count(), 200_000);
        param(&mut g, n, "count", ParamValue::Int(123));
        e.evaluate(g.graph(), 1.0, &[n]).unwrap();
        let out = e.geometry(n).unwrap();
        assert!(out.mesh.is_point_cloud());
        assert_eq!(out.vertex_count(), 123);
    }

    #[test]
    fn the_preview_shows_a_point_cloud() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let source = add_node(&mut g, "geometry.cube");
        let n = add_node(&mut g, "geometry.mesh_to_points");
        link(&mut g, source, n, "input");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(super::super::geometry_common::tests::preview_drawn(&e, n), "the preview must show the points");
        assert_eq!(e.info(n), Some("200000 points"));
    }
}
