//! Unified point editing: the functions every point node uses, on point clouds AND on Gaussian
//! splats in the same call.
//!
//! The points of a [`Geometry`] are its mesh vertices followed by its splats: point `i` is
//! vertex `i` for `i < vertex_count`, and splat `i - vertex_count` after that. Every function
//! takes a `&Geometry` and returns a new one:
//!
//! - the mesh comes out as a point cloud: the triangle indices are dropped, the normals, `uv`
//!   and texture are kept, the colors are kept (white when the mesh had none and a function
//!   writes colors);
//! - the splats keep all their attributes except those the function changes;
//! - the instances keep their matrices (the points live in the local space of the mesh, like
//!   `geometry.deform`), the material, the light and the instance colors are kept; the outline
//!   ([`crate::geometry::Shape`]) is dropped.
//!
//! Colors are LINEAR RGBA. For a splat, the color of a [`PointRef`] is its view-independent
//! color ([`SplatCloud::linear_color`]) and its alpha is the opacity; writing a color rewrites
//! the degree 0 term so that the splat renders with that color (see
//! [`SplatCloud::set_linear_color`]) and writing an alpha sets the opacity.
//!
//! Above [`PARALLEL_THRESHOLD`] points, the work is split over the cores with
//! `std::thread::scope`: the closures must be `Sync`, and must not rely on the call order.
//! Use [`point_random`] for seeded, order-independent randomness.

use std::rc::Rc;

use crate::geometry::{Geometry, Mesh, Vertex};
use crate::splats::{SH_C0, SplatCloud, linear_to_srgb};

/// Number of points from which the functions run on several threads.
pub const PARALLEL_THRESHOLD: usize = 50_000;

/// Where a point comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointKind {
    /// A mesh vertex.
    Vertex,
    /// A Gaussian splat.
    Splat,
}

/// A point as the closures see it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointRef {
    /// Index among all the points of the geometry (vertices first, then splats).
    pub index: usize,
    pub kind: PointKind,
    /// Position in the local space of the mesh.
    pub position: [f32; 3],
    /// Linear RGBA color (for a splat: view-independent color and opacity).
    pub color: [f32; 4],
}

/// Number of points: mesh vertices and splats.
pub fn count(g: &Geometry) -> usize {
    g.vertex_count() + g.splat_count()
}

/// Positions of all the points (vertices, then splats).
pub fn positions(g: &Geometry) -> Vec<[f32; 3]> {
    let mut out: Vec<[f32; 3]> = g.mesh.vertices.iter().map(|v| v.position).collect();
    if let Some(s) = &g.splats {
        out.extend_from_slice(&s.positions);
    }
    out
}

/// Linear RGBA colors of all the points (vertices, then splats).
pub fn colors(g: &Geometry) -> Vec<[f32; 4]> {
    let mut out: Vec<[f32; 4]> = (0..g.vertex_count()).map(|i| g.mesh.color(i)).collect();
    if let Some(s) = &g.splats {
        out.extend((0..s.len()).map(|i| splat_color(s, i)));
    }
    out
}

/// Point `index` (`None` if out of range).
pub fn point(g: &Geometry, index: usize) -> Option<PointRef> {
    let n = g.vertex_count();
    if index < n {
        return Some(VertexView::of(&g.mesh).point(index));
    }
    let s = g.splats.as_deref()?;
    (index - n < s.len()).then(|| splat_ref(s, n, index - n))
}

/// Keeps the points for which `keep` is true.
pub fn retain(g: &Geometry, keep: impl Fn(&PointRef) -> bool + Sync) -> Geometry {
    let mesh = &g.mesh;
    let view = VertexView::of(mesh);
    let mask = parallel_map(&mesh.vertices, |i, _| keep(&view.point(i)));
    let vertices: Vec<Vertex> = mesh.vertices.iter().zip(&mask).filter(|(_, k)| **k).map(|(v, _)| *v).collect();
    let colors = mesh
        .vertex_colors()
        .map(|c| c.iter().zip(&mask).filter(|(_, k)| **k).map(|(c, _)| *c).collect());
    let splats = g.splats.as_deref().map(|s| {
        let base = mesh.vertices.len();
        let mask = parallel_map(&s.positions, |i, _| keep(&splat_ref(s, base, i)));
        s.retain_indices(|i| mask[i])
    });
    rebuild(g, Mesh::points(vertices, colors).with_texture(mesh.texture.clone()).with_emission(mesh.emission.clone()), splats)
}

/// Filters and fades in a single pass: `weight(index, position)` is the weight of a point. A
/// point whose weight is not above 0 is removed; below 1, the weight multiplies its alpha (the
/// opacity of a splat); from 1 up, the point is kept as it is. A mesh without colors gets some
/// only if one of its vertices is faded.
///
/// Faster than [`retain`] followed by [`fade`] on large inputs: the colors are not read to
/// decide, and the attributes are gathered on several threads.
pub fn filter_fade(g: &Geometry, weight: impl Fn(usize, [f32; 3]) -> f32 + Sync) -> Geometry {
    let mesh = &g.mesh;
    let view = VertexView::of(mesh);
    let weights = parallel_map(&mesh.vertices, |i, v| weight(i, v.position));
    let kept = kept_indices(&weights);
    let vertices = gather(&mesh.vertices, &kept);
    let faded = kept.iter().any(|&i| weights[i as usize] < 1.0);
    let colors = (faded || view.colors.is_some()).then(|| {
        parallel_map(&kept, |_, &i| {
            let mut c = view.colors.map_or([1.0; 4], |c| c[i as usize]);
            if faded {
                c[3] *= weights[i as usize].min(1.0);
            }
            c
        })
    });
    let splats = g.splats.as_deref().map(|s| {
        let base = mesh.vertices.len();
        let weights = parallel_map(&s.positions, |i, p| weight(base + i, *p));
        let kept = kept_indices(&weights);
        let rest = match s.rest_len() {
            0 => Vec::new(),
            9 => gather_rows::<9>(&s.rest, &kept),
            24 => gather_rows::<24>(&s.rest, &kept),
            _ => gather_rows::<45>(&s.rest, &kept),
        };
        SplatCloud {
            sh_degree: s.sh_degree,
            positions: gather(&s.positions, &kept),
            scales: gather(&s.scales, &kept),
            rotations: gather(&s.rotations, &kept),
            opacities: parallel_map(&kept, |_, &i| (s.opacities[i as usize] * weights[i as usize].min(1.0)).clamp(0.0, 1.0)),
            dc: gather(&s.dc, &kept),
            rest,
        }
    });
    rebuild(g, Mesh::points(vertices, colors).with_texture(mesh.texture.clone()).with_emission(mesh.emission.clone()), splats)
}

/// What [`filter_style`] changes on a kept point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointStyle {
    /// New position (local space).
    pub position: [f32; 3],
    /// Linear RGB mixed into the color.
    pub tint: [f32; 3],
    /// Proportion of `tint` in the final color, `[0, 1]`; 0 leaves the color untouched.
    pub amount: f32,
    /// Proportion of the missing alpha that is added (after the weight), `[0, 1]`.
    pub boost: f32,
}

impl PointStyle {
    /// Only the position: color and alpha unchanged.
    pub fn at(position: [f32; 3]) -> Self {
        Self { position, tint: [0.0; 3], amount: 0.0, boost: 0.0 }
    }

    fn apply(&self, color: [f32; 4], weight: f32) -> [f32; 4] {
        let t = self.amount.clamp(0.0, 1.0);
        let rgb: [f32; 3] = std::array::from_fn(|k| color[k] + (self.tint[k] - color[k]) * t);
        let alpha = (color[3] * weight.min(1.0)).clamp(0.0, 1.0);
        [rgb[0], rgb[1], rgb[2], alpha + (1.0 - alpha) * self.boost.clamp(0.0, 1.0)]
    }
}

/// [`filter_fade`] that also restyles the kept points: `style(index, position)` moves, tints
/// and brightens a point whose `weight` is above 0 (it is not called for the removed ones).
/// `index` is the index in the input. A tinted splat loses its view-dependent terms. A mesh
/// without colors gets some only if one of its vertices is faded, tinted or boosted.
pub fn filter_style(
    g: &Geometry,
    weight: impl Fn(usize, [f32; 3]) -> f32 + Sync,
    style: impl Fn(usize, [f32; 3]) -> PointStyle + Sync,
) -> Geometry {
    let mesh = &g.mesh;
    let view = VertexView::of(mesh);
    let weights = parallel_map(&mesh.vertices, |i, v| weight(i, v.position));
    let kept = kept_indices(&weights);
    let styles = parallel_map(&kept, |_, &i| style(i as usize, view.vertices[i as usize].position));
    let vertices = parallel_map(&kept, |k, &i| Vertex { position: styles[k].position, ..view.vertices[i as usize] });
    let recolored = kept.iter().zip(&styles).any(|(&i, s)| weights[i as usize] < 1.0 || s.amount > 0.0 || s.boost > 0.0);
    let colors = (recolored || view.colors.is_some())
        .then(|| parallel_map(&kept, |k, &i| styles[k].apply(view.colors.map_or([1.0; 4], |c| c[i as usize]), weights[i as usize])));
    let splats = g.splats.as_deref().map(|s| {
        let base = mesh.vertices.len();
        let weights = parallel_map(&s.positions, |i, p| weight(base + i, *p));
        let kept = kept_indices(&weights);
        let styles = parallel_map(&kept, |_, &i| style(base + i as usize, s.positions[i as usize]));
        let mut rest = match s.rest_len() {
            0 => Vec::new(),
            9 => gather_rows::<9>(&s.rest, &kept),
            24 => gather_rows::<24>(&s.rest, &kept),
            _ => gather_rows::<45>(&s.rest, &kept),
        };
        // Same rewrite as `SplatCloud::set_linear_color`, on several threads.
        let dc = parallel_map(&kept, |k, &i| {
            let i = i as usize;
            if styles[k].amount <= 0.0 {
                return s.dc[i];
            }
            let c = s.linear_color(i);
            let new = styles[k].apply([c[0], c[1], c[2], 1.0], 1.0);
            [new[0], new[1], new[2]].map(|c| (linear_to_srgb(c) - 0.5) / SH_C0)
        });
        let n = s.rest_len();
        for (k, _) in styles.iter().enumerate().filter(|(_, st)| st.amount > 0.0) {
            rest[k * n..(k + 1) * n].fill(0.0);
        }
        SplatCloud {
            sh_degree: s.sh_degree,
            positions: parallel_map(&styles, |_, st| st.position),
            scales: gather(&s.scales, &kept),
            rotations: gather(&s.rotations, &kept),
            opacities: parallel_map(&kept, |k, &i| {
                let i = i as usize;
                styles[k].apply([0.0, 0.0, 0.0, s.opacities[i]], weights[i])[3]
            }),
            dc,
            rest,
        }
    });
    rebuild(g, Mesh::points(vertices, colors).with_texture(mesh.texture.clone()).with_emission(mesh.emission.clone()), splats)
}

/// Moves the points: `f(index, position)` returns the new position (local space).
pub fn map_positions(g: &Geometry, f: impl Fn(usize, [f32; 3]) -> [f32; 3] + Sync) -> Geometry {
    let mesh = &g.mesh;
    let vertices = parallel_map(&mesh.vertices, |i, v| Vertex { position: f(i, v.position), ..*v });
    let splats = g.splats.as_deref().map(|s| {
        let base = mesh.vertices.len();
        SplatCloud { positions: parallel_map(&s.positions, |i, p| f(base + i, *p)), ..s.clone() }
    });
    let colors = mesh.vertex_colors().map(<[_]>::to_vec);
    rebuild(g, Mesh::points(vertices, colors).with_texture(mesh.texture.clone()).with_emission(mesh.emission.clone()), splats)
}

/// Recolors the points: `f(point)` returns the new linear RGBA color (for a splat, the alpha
/// is its new opacity).
pub fn map_colors(g: &Geometry, f: impl Fn(&PointRef) -> [f32; 4] + Sync) -> Geometry {
    let mesh = &g.mesh;
    let view = VertexView::of(mesh);
    let colors = parallel_map(&mesh.vertices, |i, _| f(&view.point(i)));
    let splats = g.splats.as_deref().map(|s| {
        let base = mesh.vertices.len();
        let new = parallel_map(&s.positions, |i, _| f(&splat_ref(s, base, i)));
        let mut out = s.clone();
        for (i, c) in new.iter().enumerate() {
            let old = splat_color(s, i);
            // An unchanged color keeps its view-dependent terms.
            if old[..3] != c[..3] {
                out.set_linear_color(i, [c[0], c[1], c[2]]);
            }
            out.opacities[i] = c[3].clamp(0.0, 1.0);
        }
        out
    });
    let vertices = mesh.vertices.clone();
    rebuild(g, Mesh::points(vertices, Some(colors)).with_texture(mesh.texture.clone()).with_emission(mesh.emission.clone()), splats)
}

/// Repaints the points without touching the structure: unlike [`map_colors`], the mesh keeps its
/// triangles and its outline (only the vertex colors change).
///
/// `f(point)` returns `(rgb, alpha)`: `alpha` is the new alpha (the opacity of a splat), `rgb`
/// the new linear RGB color, or `None` to leave the color alone. A repainted splat gets a new
/// degree 0 term; its view-dependent terms are cleared if `clear_view_dependent`, otherwise
/// kept (they then still shift the color with the viewing angle).
pub fn recolor(g: &Geometry, clear_view_dependent: bool, f: impl Fn(&PointRef) -> (Option<[f32; 3]>, f32) + Sync) -> Geometry {
    let mesh = &g.mesh;
    let new_mesh = if mesh.vertices.is_empty() {
        mesh.clone()
    } else {
        let view = VertexView::of(mesh);
        let colors = parallel_map(&mesh.vertices, |i, _| {
            let p = view.point(i);
            let (rgb, alpha) = f(&p);
            let c = rgb.unwrap_or([p.color[0], p.color[1], p.color[2]]);
            [c[0], c[1], c[2], alpha]
        });
        let out = Mesh::new(mesh.vertices.clone(), mesh.indices.clone());
        Rc::new(out.with_colors(Some(colors)).with_texture(mesh.texture.clone()).with_emission(mesh.emission.clone()))
    };
    let splats = g.splats.as_deref().map(|s| {
        let base = mesh.vertices.len();
        let new = parallel_map(&s.positions, |i, _| f(&splat_ref(s, base, i)));
        let mut out = s.clone();
        for (i, (rgb, alpha)) in new.into_iter().enumerate() {
            match rgb {
                Some(rgb) if clear_view_dependent => out.set_linear_color(i, rgb),
                Some(rgb) => out.dc[i] = rgb.map(|c| (linear_to_srgb(c) - 0.5) / SH_C0),
                None => {}
            }
            out.opacities[i] = alpha.clamp(0.0, 1.0);
        }
        Rc::new(out)
    });
    let mut out = Geometry::with_instances(new_mesh, g.instances.clone()).inheriting_from(g);
    out.splats = splats;
    out.shape = g.shape.clone();
    out
}

/// Sets every point to the linear RGB of `color`; its alpha MULTIPLIES the current alpha (the
/// opacity of a splat).
pub fn set_color(g: &Geometry, color: [f32; 4]) -> Geometry {
    map_colors(g, |p| [color[0], color[1], color[2], p.color[3] * color[3]])
}

/// Fades the points: their alpha (the opacity of a splat) is multiplied by `f(point)`
/// (clamped to `[0, 1]`). The RGB colors and the view-dependent terms are untouched.
pub fn fade(g: &Geometry, f: impl Fn(&PointRef) -> f32 + Sync) -> Geometry {
    map_colors(g, |p| [p.color[0], p.color[1], p.color[2], p.color[3] * f(p).clamp(0.0, 1.0)])
}

/// Deterministic 64-bit hash of a point index for a seed (SplitMix64 finalizer): the same
/// `(seed, index)` always gives the same value, whatever the thread or the order.
///
/// CPU only. The deformers, which also run on the GPU, use the 32-bit
/// [`crate::deform::point_hash`] instead.
pub fn point_hash(seed: u64, index: u64) -> u64 {
    let mut z = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ index.wrapping_add(0xD1B5_4A32_D192_ED03);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Deterministic random number in `[0, 1)` for a point index and a seed (see [`point_hash`]).
pub fn point_random(seed: u64, index: u64) -> f32 {
    // 24 bits: exactly representable, strictly below 1.
    (point_hash(seed, index) >> 40) as f32 / (1u64 << 24) as f32
}

// ---------------------------------------------------------------------------------------------

/// The vertices and colors of a mesh, shareable between threads (a `Mesh` is not `Sync`).
#[derive(Clone, Copy)]
struct VertexView<'a> {
    vertices: &'a [Vertex],
    colors: Option<&'a [[f32; 4]]>,
}

impl<'a> VertexView<'a> {
    fn of(mesh: &'a Mesh) -> Self {
        Self { vertices: &mesh.vertices, colors: mesh.vertex_colors() }
    }

    fn point(&self, i: usize) -> PointRef {
        let color = self.colors.map_or([1.0; 4], |c| c[i]);
        PointRef { index: i, kind: PointKind::Vertex, position: self.vertices[i].position, color }
    }
}

fn splat_color(s: &SplatCloud, i: usize) -> [f32; 4] {
    let c = s.linear_color(i);
    [c[0], c[1], c[2], s.opacities[i]]
}

fn splat_ref(s: &SplatCloud, base: usize, i: usize) -> PointRef {
    PointRef { index: base + i, kind: PointKind::Splat, position: s.positions[i], color: splat_color(s, i) }
}

/// Indices of the weights above 0, in order.
fn kept_indices(weights: &[f32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(weights.len());
    out.extend(weights.iter().enumerate().filter(|(_, w)| **w > 0.0).map(|(i, _)| i as u32));
    out
}

/// The items of `src` at the indices `kept`.
fn gather<T: Copy + Send + Sync>(src: &[T], kept: &[u32]) -> Vec<T> {
    parallel_map(kept, |_, &i| src[i as usize])
}

/// The rows of `N` floats of `src` at the indices `kept`.
fn gather_rows<const N: usize>(src: &[f32], kept: &[u32]) -> Vec<f32> {
    gather(src.as_chunks::<N>().0, kept).into_flattened()
}

/// New geometry with the instances, material and light of `g`.
fn rebuild(g: &Geometry, mesh: Mesh, splats: Option<SplatCloud>) -> Geometry {
    let mut out = Geometry::with_instances(Rc::new(mesh), g.instances.clone()).inheriting_from(g);
    out.splats = splats.map(Rc::new);
    out
}

/// Number of threads for `n` items: 1 below [`PARALLEL_THRESHOLD`].
fn threads_for(n: usize) -> usize {
    if n < PARALLEL_THRESHOLD {
        return 1;
    }
    let cores = std::thread::available_parallelism().map_or(1, |c| c.get());
    cores.min(n / (PARALLEL_THRESHOLD / 4)).clamp(1, 64)
}

/// `f(index, item)` for every item, in order, on several threads for large inputs.
pub fn parallel_map<T: Sync, U: Send>(src: &[T], f: impl Fn(usize, &T) -> U + Sync) -> Vec<U> {
    let n = src.len();
    let threads = threads_for(n);
    if threads <= 1 {
        return src.iter().enumerate().map(|(i, t)| f(i, t)).collect();
    }
    let chunk = n.div_ceil(threads);
    let mut out: Vec<U> = Vec::with_capacity(n);
    let f = &f;
    std::thread::scope(|scope| {
        for (k, (dst, part)) in out.spare_capacity_mut()[..n].chunks_mut(chunk).zip(src.chunks(chunk)).enumerate() {
            scope.spawn(move || {
                for (j, (d, x)) in dst.iter_mut().zip(part).enumerate() {
                    d.write(f(k * chunk + j, x));
                }
            });
        }
    });
    // SAFETY: the chunks cover the `n` first slots exactly once and every slot of a chunk was
    // written by its thread; `scope` joined all the threads (a panic propagates before this
    // line, leaving `out` empty, which only leaks the values written).
    unsafe { out.set_len(n) };
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::{Instance, cube, translation};
    use crate::splats::srgb_to_linear;

    fn vertex(p: [f32; 3]) -> Vertex {
        Vertex { position: p, normal: [0.0; 3], uv: [0.0; 2] }
    }

    fn cloud(n: usize) -> Geometry {
        let vertices = (0..n).map(|i| vertex([i as f32, 0.0, 0.0])).collect();
        let colors = (0..n).map(|i| [i as f32 / n as f32, 0.5, 1.0, 1.0]).collect();
        Geometry::from_mesh(Mesh::points(vertices, Some(colors)))
    }

    fn splats(n: usize) -> SplatCloud {
        let mut s = SplatCloud::new(1);
        let rest = [0.25f32; 9];
        for i in 0..n {
            s.push([0.0, i as f32, 0.0], [0.1; 3], [1.0, 0.0, 0.0, 0.0], 0.8, [0.0; 3], &rest);
        }
        s
    }

    /// 3 colored points and 2 splats, two instances.
    fn mixed() -> Geometry {
        cloud(3)
            .with_splats(Some(Rc::new(splats(2))))
            .with_other_instances(vec![Instance::identity(), Instance { matrix: translation([5.0, 0.0, 0.0]), color: [1.0; 4], ..Instance::identity() }])
    }

    #[test]
    fn count_positions_and_colors_cover_vertices_then_splats() {
        let g = mixed();
        assert_eq!(count(&g), 5);
        let p = positions(&g);
        assert_eq!(p[2], [2.0, 0.0, 0.0]);
        assert_eq!(p[4], [0.0, 1.0, 0.0]);
        let c = colors(&g);
        assert_eq!(c[1], [1.0 / 3.0, 0.5, 1.0, 1.0]);
        // dc = 0: display gray 0.5, opacity 0.8.
        assert!((c[3][0] - srgb_to_linear(0.5)).abs() < 1e-6 && c[3][3] == 0.8);
        assert_eq!(point(&g, 4).unwrap().kind, PointKind::Splat);
        assert_eq!(point(&g, 4).unwrap().index, 4);
        assert!(point(&g, 5).is_none());
    }

    #[test]
    fn retain_filters_points_and_splats_and_keeps_instances() {
        let g = mixed();
        let r = retain(&g, |p| p.index % 2 == 0);
        // Vertices 0 and 2, splat index 4 (the second splat).
        assert_eq!(r.vertex_count(), 2);
        assert_eq!(r.mesh.vertices[1].position, [2.0, 0.0, 0.0]);
        assert_eq!(r.mesh.vertex_colors().unwrap()[1], [2.0 / 3.0, 0.5, 1.0, 1.0]);
        assert_eq!(r.splat_count(), 1);
        assert_eq!(r.splats.as_ref().unwrap().positions[0], [0.0, 1.0, 0.0]);
        assert_eq!(r.instances, g.instances);
        // A mesh becomes a point cloud.
        let c = retain(&Geometry::from_mesh(cube([1.0; 3], 1)), |p| p.position[1] > 0.0);
        assert!(c.mesh.is_point_cloud());
        assert_eq!(c.vertex_count(), 12, "the top face and the top rows of the four sides");
        assert!(c.mesh.colors.is_none(), "no color invented by a filter");
        // By kind.
        assert_eq!(retain(&g, |p| p.kind == PointKind::Splat).vertex_count(), 0);
    }

    #[test]
    fn map_positions_moves_points_and_splats() {
        let g = mixed();
        let m = map_positions(&g, |i, p| [p[0], p[1], p[2] + i as f32]);
        assert_eq!(m.mesh.vertices[2].position, [2.0, 0.0, 2.0]);
        let s = m.splats.as_ref().unwrap();
        assert_eq!(s.positions[1], [0.0, 1.0, 4.0]);
        assert_eq!(s.rest, g.splats.as_ref().unwrap().rest, "only the positions change");
        assert_eq!(m.mesh.vertex_colors(), g.mesh.vertex_colors());
        assert_eq!(m.instances.len(), 2);
    }

    #[test]
    fn map_colors_rewrites_vertex_colors_and_splat_dc() {
        let g = mixed();
        let red = map_colors(&g, |p| if p.kind == PointKind::Splat { [1.0, 0.0, 0.0, 0.5] } else { [0.0, 1.0, 0.0, 1.0] });
        assert_eq!(red.mesh.vertex_colors().unwrap()[0], [0.0, 1.0, 0.0, 1.0]);
        let s = red.splats.as_ref().unwrap();
        let c = s.linear_color(0);
        assert!((c[0] - 1.0).abs() < 1e-4 && c[1].abs() < 1e-4 && c[2].abs() < 1e-4, "{c:?}");
        assert!((s.dc[0][0] - 0.5 / SH_C0).abs() < 1e-4);
        assert_eq!(s.opacities[0], 0.5);
        assert!(s.rest.iter().all(|&v| v == 0.0), "the recolored splats lose their view-dependent terms");

        // A mesh without colors gets some.
        let cube = map_colors(&Geometry::from_mesh(cube([1.0; 3], 1)), |p| [p.position[0] + 0.5, 0.0, 0.0, 1.0]);
        assert_eq!(cube.mesh.vertex_colors().unwrap().len(), 24);
    }

    #[test]
    fn set_color_and_fade_multiply_alpha_and_opacity() {
        let g = mixed();
        let blue = set_color(&g, [0.0, 0.0, 1.0, 0.5]);
        assert_eq!(blue.mesh.vertex_colors().unwrap()[2], [0.0, 0.0, 1.0, 0.5]);
        assert!((blue.splats.as_ref().unwrap().opacities[1] - 0.4).abs() < 1e-6);

        let faded = fade(&g, |p| if p.kind == PointKind::Splat { 0.5 } else { 0.25 });
        assert_eq!(faded.mesh.vertex_colors().unwrap()[1], [1.0 / 3.0, 0.5, 1.0, 0.25]);
        let s = faded.splats.as_ref().unwrap();
        assert!((s.opacities[0] - 0.4).abs() < 1e-6);
        assert_eq!(s.rest, g.splats.as_ref().unwrap().rest, "fading keeps the view-dependent terms");
        assert_eq!(s.dc, g.splats.as_ref().unwrap().dc);
    }

    #[test]
    fn filter_fade_removes_fades_and_keeps_attributes() {
        let g = mixed();
        // Vertex 0 removed, vertex 1 faded, the others kept; first splat faded, second removed.
        let w = [0.0, 0.5, 2.0, 0.25, -1.0];
        let out = filter_fade(&g, |i, _| w[i]);
        assert!(out.mesh.is_point_cloud());
        assert_eq!(out.vertex_count(), 2);
        assert_eq!(out.mesh.vertex_colors().unwrap(), [[1.0 / 3.0, 0.5, 1.0, 0.5], [2.0 / 3.0, 0.5, 1.0, 1.0]]);
        let (s, before) = (out.splats.as_ref().unwrap(), g.splats.as_ref().unwrap());
        assert!(s.is_consistent());
        assert_eq!(s.len(), 1);
        assert!((s.opacities[0] - 0.2).abs() < 1e-6);
        assert_eq!(s.rest, before.rest_of(0));
        assert_eq!(out.instances, g.instances);
        // Without fading, no color is invented.
        let plain = Geometry::from_mesh(cube([1.0; 3], 1));
        assert!(filter_fade(&plain, |_, _| 1.0).mesh.colors.is_none());
        assert_eq!(filter_fade(&plain, |_, _| 0.5).mesh.vertex_colors().unwrap()[0], [1.0, 1.0, 1.0, 0.5]);
        // Large inputs give the same result as the sequential filter.
        let n = PARALLEL_THRESHOLD * 3 + 5;
        let big = cloud(n).with_splats(Some(Rc::new(splats(n))));
        let out = filter_fade(&big, |i, _| if i % 3 == 0 { 1.0 } else { 0.0 });
        let expected = retain(&big, |p| p.index % 3 == 0);
        assert_eq!(positions(&out), positions(&expected));
        assert_eq!(out.splats.as_ref().unwrap().rest, expected.splats.as_ref().unwrap().rest);
    }

    #[test]
    fn point_hash_is_deterministic_and_spread() {
        assert_eq!(point_hash(7, 42), point_hash(7, 42));
        assert_ne!(point_hash(7, 42), point_hash(8, 42));
        assert_ne!(point_hash(7, 42), point_hash(7, 43));
        let n = 10_000;
        let mean = (0..n).map(|i| point_random(3, i) as f64).sum::<f64>() / n as f64;
        assert!((mean - 0.5).abs() < 0.02, "{mean}");
        assert!((0..n).all(|i| (0.0..1.0).contains(&point_random(3, i))));
    }

    #[test]
    fn big_inputs_run_on_several_threads_with_the_same_result() {
        let n = PARALLEL_THRESHOLD * 4 + 17;
        let big = cloud(n).with_splats(Some(Rc::new(splats(PARALLEL_THRESHOLD + 3))));
        let moved = map_positions(&big, |i, p| [p[0] + point_random(1, i as u64), p[1], p[2]]);
        for i in [0, 1, n / 2, n - 1] {
            assert_eq!(moved.mesh.vertices[i].position[0], i as f32 + point_random(1, i as u64));
        }
        let last = PARALLEL_THRESHOLD + 2;
        assert_eq!(moved.splats.as_ref().unwrap().positions[last][0], point_random(1, (n + last) as u64));
        let kept = retain(&big, |p| point_random(9, p.index as u64) < 0.5);
        let expected = (0..count(&big)).filter(|&i| point_random(9, i as u64) < 0.5).count();
        assert_eq!(count(&kept), expected);
    }

    /// `cargo test --release -p projekt-engine --lib points::tests::bench -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_map_positions_one_million() {
        let g = cloud(1_000_000);
        let start = std::time::Instant::now();
        let runs = 20;
        for _ in 0..runs {
            std::hint::black_box(map_positions(&g, |_, p| [p[0] * 2.0, p[1], p[2]]));
        }
        println!("map_positions, 1M points: {:.2} ms", start.elapsed().as_secs_f64() * 1000.0 / runs as f64);
    }
}
