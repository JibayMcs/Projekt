//! `texture.grid_warp`: deforms an image with a grid of control points (video mapping, like the
//! Grid Warp of Resolume or Stoner).
//!
//! Forward mapping: a mesh of `(cols - 1) * (rows - 1) * subdivision^2` quads is built on the
//! CPU, its vertices interpolated from the control points (bilinear, or bicubic Catmull-Rom
//! passing through the points), and textured with the source image, so there is no hole. The
//! mesh is rebuilt only when the points or the settings change.
//!
//! Antialiasing: the mesh is first drawn at twice the resolution into a work texture that
//! stores, per sample, the displacement between the sample position and its source uv, with a
//! coverage. A final pass averages the four samples of each pixel and reads the source once at
//! the mean uv: edges are antialiased and an identity grid keeps the image sharp.

use std::hash::{DefaultHasher, Hash, Hasher};

use projekt_graph::{TextureFormat, regular_grid, resample_grid};
use wgpu::util::DeviceExt;

use crate::bindings::{Binding, BindingKind};
use crate::render3d::{Draw, Render3dConfig, Target3d, VertexLayout};
use crate::{Context, NodeTexture, OpResult, Operator, Uniforms, header, operator};

/// Largest number of control points per axis (same as the node definition).
const GRID_MAX: usize = 17;

/// Mesh pass: writes (uv - screen position, coverage, grid line) at twice the resolution.
const MESH: &str = r#"
struct U { p: vec4<f32>, s: vec4<f32> };
@group(0) @binding(0) var<uniform> u: U;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) g: vec2<f32>,
};

@vertex
fn vs(@location(0) p: vec2<f32>, @location(1) uv: vec2<f32>, @location(2) g: vec2<f32>) -> VOut {
    var o: VOut;
    o.pos = vec4<f32>(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
    o.uv = uv;
    o.g = g;
    return o;
}

@fragment
fn fs(in: VOut) -> @location(0) vec4<f32> {
    // u.p.xy = size of the work texture, u.s.x = 1 to draw the control grid lines.
    let screen = in.pos.xy / u.p.xy;
    // Distance (in samples) to the nearest control grid line.
    let w = max(fwidth(in.g), vec2<f32>(1e-6));
    let d = abs(fract(in.g + 0.5) - 0.5) / w;
    let line = (1.0 - clamp(min(d.x, d.y) - 0.5, 0.0, 1.0)) * u.s.x;
    return vec4<f32>(in.uv - screen, 1.0, line);
}
"#;

/// Final pass: resolves the four samples of a pixel and samples the source.
const RESOLVE: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    // u.s.x = 1 to mask outside the deformed surface (otherwise the source shows through).
    let a = textureSampleLevel(warped, smp, in.uv, 0.0);
    let base = textureSampleLevel(input, smp, in.uv, 0.0);
    let background = select(base, vec4<f32>(0.0), u.s.x > 0.5);
    let cov = a.z;
    if (cov <= 1e-4) {
        return background;
    }
    let st = in.uv + a.xy / cov;
    let c = textureSampleLevel(input, smp, st, 0.0);
    var rgb = c.rgb;
    let line = clamp(a.w / cov, 0.0, 1.0);
    rgb = mix(rgb, vec3<f32>(1.0, 0.15, 0.55), line);
    let alpha = max(c.a, line) * min(cov, 1.0);
    // Warped surface over the background (straight alpha).
    let out_a = alpha + background.a * (1.0 - alpha);
    if (out_a <= 1e-6) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>((rgb * alpha + background.rgb * background.a * (1.0 - alpha)) / out_a, out_a);
}
"#;

/// Position of the grid point `(i, j)`, extended past the border by linear extrapolation (so
/// that a regular grid stays exactly regular under the Catmull-Rom spline).
fn point(pts: &[[f32; 2]], cols: usize, rows: usize, i: isize, j: isize) -> [f32; 2] {
    let (c, r) = (cols as isize, rows as isize);
    let extrapolate = |edge: [f32; 2], next: [f32; 2]| [2.0 * edge[0] - next[0], 2.0 * edge[1] - next[1]];
    if i < 0 {
        extrapolate(point(pts, cols, rows, 0, j), point(pts, cols, rows, 1, j))
    } else if i >= c {
        extrapolate(point(pts, cols, rows, c - 1, j), point(pts, cols, rows, c - 2, j))
    } else if j < 0 {
        extrapolate(point(pts, cols, rows, i, 0), point(pts, cols, rows, i, 1))
    } else if j >= r {
        extrapolate(point(pts, cols, rows, i, r - 1), point(pts, cols, rows, i, r - 2))
    } else {
        pts[j as usize * cols + i as usize]
    }
}

/// Catmull-Rom spline through `p1` (t = 0) and `p2` (t = 1).
fn catmull_rom(p: [[f32; 2]; 4], t: f32) -> [f32; 2] {
    let k = |a: usize| {
        let (p0, p1, p2, p3) = (p[0][a], p[1][a], p[2][a], p[3][a]);
        0.5 * (2.0 * p1 + (p2 - p0) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t * t + (3.0 * p1 - p0 - 3.0 * p2 + p3) * t * t * t)
    };
    [k(0), k(1)]
}

/// Position of the deformed surface at lattice coordinates `(x, y)` (`0..=cols-1`, `0..=rows-1`):
/// bilinear between the control points, or bicubic Catmull-Rom when `smooth` (it passes through
/// every control point). `pts` must hold `cols * rows` points, with `cols, rows >= 2`.
pub(crate) fn surface(pts: &[[f32; 2]], cols: usize, rows: usize, smooth: bool, x: f32, y: f32) -> [f32; 2] {
    let i0 = (x.floor().max(0.0) as usize).min(cols - 2);
    let j0 = (y.floor().max(0.0) as usize).min(rows - 2);
    let (fx, fy) = (x - i0 as f32, y - j0 as f32);
    let at = |i: isize, j: isize| point(pts, cols, rows, i, j);
    let (i0, j0) = (i0 as isize, j0 as isize);
    if !smooth {
        let mix = |a: [f32; 2], b: [f32; 2], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        let top = mix(at(i0, j0), at(i0 + 1, j0), fx);
        let bottom = mix(at(i0, j0 + 1), at(i0 + 1, j0 + 1), fx);
        return mix(top, bottom, fy);
    }
    let row = |dj: isize| catmull_rom([at(i0 - 1, j0 + dj), at(i0, j0 + dj), at(i0 + 1, j0 + dj), at(i0 + 2, j0 + dj)], fx);
    catmull_rom([row(-1), row(0), row(1), row(2)], fy)
}

/// Control points to use for a `cols` x `rows` grid: the parameter if its length matches,
/// otherwise resampled from the closest grid shape that matches its length (or a regular
/// grid). The flag tells that the parameter was inconsistent.
pub(crate) fn effective_points(points: &[[f32; 2]], cols: usize, rows: usize) -> (Vec<[f32; 2]>, bool) {
    if points.len() == cols * rows {
        return (points.to_vec(), false);
    }
    let closest = (2..=GRID_MAX)
        .flat_map(|c| (2..=GRID_MAX).map(move |r| (c, r)))
        .filter(|(c, r)| c * r == points.len())
        .min_by_key(|(c, r)| c.abs_diff(cols) + r.abs_diff(rows));
    match closest {
        Some((c, r)) => (resample_grid(points, c, r, cols, rows), true),
        None => (regular_grid(cols, rows), true),
    }
}

/// Vertex of the mesh: position and source uv (normalized), lattice coordinates.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub(crate) struct MeshVertex {
    pub(crate) position: [f32; 2],
    uv: [f32; 2],
    grid: [f32; 2],
}

/// Vertices and triangle indices of the deformed grid.
pub(crate) fn build_mesh(pts: &[[f32; 2]], cols: usize, rows: usize, smooth: bool, subdivision: usize) -> (Vec<MeshVertex>, Vec<u32>) {
    let (nx, ny) = ((cols - 1) * subdivision + 1, (rows - 1) * subdivision + 1);
    let mut vertices = Vec::with_capacity(nx * ny);
    for b in 0..ny {
        let y = b as f32 / subdivision as f32;
        for a in 0..nx {
            let x = a as f32 / subdivision as f32;
            vertices.push(MeshVertex {
                position: surface(pts, cols, rows, smooth, x, y),
                uv: [x / (cols - 1) as f32, y / (rows - 1) as f32],
                grid: [x, y],
            });
        }
    }
    let mut indices = Vec::with_capacity((nx - 1) * (ny - 1) * 6);
    for b in 0..ny - 1 {
        for a in 0..nx - 1 {
            let i = (b * nx + a) as u32;
            let (right, below) = (i + 1, i + nx as u32);
            indices.extend_from_slice(&[i, right, below, right, below + 1, below]);
        }
    }
    (vertices, indices)
}

/// GPU buffers of a mesh made by [`build_mesh`].
pub(crate) struct MeshBuffers {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    count: u32,
}

impl MeshBuffers {
    pub(crate) fn new(device: &wgpu::Device, vertices: &[MeshVertex], indices: &[u32]) -> Self {
        let buffer = |bytes: &[u8], usage| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("projekt.grid_warp"), contents: bytes, usage });
        Self {
            vertices: buffer(bytemuck::cast_slice(vertices), wgpu::BufferUsages::VERTEX),
            indices: buffer(bytemuck::cast_slice(indices), wgpu::BufferUsages::INDEX),
            count: indices.len() as u32,
        }
    }

    pub(crate) fn bytes(&self) -> u64 {
        self.vertices.size() + self.indices.size()
    }
}

/// Clears `work` and draws the mesh into it: displacement (source uv minus screen position) in
/// `xy`, coverage in `z`, control grid lines in `w`. `work` is usually twice the output size.
pub(crate) fn draw_displacement(ctx: &mut Context<'_>, work: &NodeTexture, mesh: &MeshBuffers, show_grid: bool) -> Result<(), String> {
    let mut config = Render3dConfig::new(wgpu::TextureFormat::Rgba16Float);
    config.depth = false;
    config.bindings = vec![BindingKind::Uniform];
    config.layouts = vec![VertexLayout {
        step: wgpu::VertexStepMode::Vertex,
        stride: std::mem::size_of::<MeshVertex>() as u64,
        attributes: vec![(wgpu::VertexFormat::Float32x2, 0), (wgpu::VertexFormat::Float32x2, 8), (wgpu::VertexFormat::Float32x2, 16)],
    }];
    let pipeline = ctx.pipeline_3d("texture.grid_warp.mesh", &config, || MESH.to_string())?;
    let data: [f32; 8] = [work.width as f32, work.height as f32, 0.0, 0.0, if show_grid { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0];
    ctx.draw_3d(
        &pipeline,
        &Target3d { color: &work.view, depth: None, background: [0.0; 4] },
        &[Binding::Uniform(bytemuck::bytes_of(&data))],
        &Draw { vertices: &[&mesh.vertices], indices: Some((&mesh.indices, mesh.count)), vertex_count: 0, instance_count: 1 },
    );
    Ok(())
}

#[derive(Default)]
struct GridWarp {
    /// Mesh and the hash of the points and settings it was built from.
    mesh: Option<(u64, MeshBuffers)>,
    work: Option<NodeTexture>,
    warning: Option<String>,
}

impl Operator for GridWarp {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let p = &ctx.params;
        let cols = p.int("cols").clamp(2, GRID_MAX as i32) as usize;
        let rows = p.int("rows").clamp(2, GRID_MAX as i32) as usize;
        let smooth = p.int("interpolation") == 1;
        let subdivision = p.int("subdivision").clamp(4, 64) as usize;
        let (points, inconsistent) = effective_points(&p.points("points"), cols, rows);
        self.warning = inconsistent.then(|| projekt_i18n::t!("engine.texture.grid_warp.bad_points", cols = cols, rows = rows));
        let (show_grid, mask) = (p.bool("show_grid"), p.bool("mask"));

        // The mesh only changes with the points and the settings.
        let mut h = DefaultHasher::new();
        (cols, rows, smooth, subdivision).hash(&mut h);
        points.iter().flatten().for_each(|v| v.to_bits().hash(&mut h));
        let key = h.finish();
        if self.mesh.as_ref().is_none_or(|(k, _)| *k != key) {
            let (vertices, indices) = build_mesh(&points, cols, rows, smooth, subdivision);
            self.mesh = Some((key, MeshBuffers::new(ctx.device, &vertices, &indices)));
        }
        let (_, mesh) = self.mesh.as_ref().expect("mesh built above");

        let size = (output.width * 2, output.height * 2);
        if self.work.as_ref().is_none_or(|w| (w.width, w.height) != size) {
            self.work = Some(ctx.create_texture(size.0, size.1, TextureFormat::Rgba16Float));
        }
        let work = self.work.as_ref().expect("work texture created above");

        draw_displacement(ctx, work, mesh, show_grid)?;

        let uniforms = Uniforms { s: [if mask { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0], ..Default::default() };
        let pipeline = ctx.pipeline("texture.grid_warp.resolve", &["warped", "input"], || format!("{}{}", header(&["warped", "input"]), RESOLVE))?;
        let input = ctx.view_or_empty("input");
        ctx.draw(&pipeline, &output.view, &uniforms, &[&work.view, &input]);
        Ok(OpResult::Image)
    }

    fn warning(&self) -> Option<String> {
        self.warning.clone()
    }

    fn gpu_bytes(&self) -> u64 {
        let work = self.work.as_ref().map_or(0, |w| u64::from(w.width) * u64::from(w.height) * 8);
        let mesh = self.mesh.as_ref().map_or(0, |(_, m)| m.bytes());
        work + mesh
    }
}

operator!("texture.grid_warp", GridWarp);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    fn warped_points() -> Vec<[f32; 2]> {
        let mut p = regular_grid(3, 3);
        p[4] = [0.7, 0.3];
        p
    }

    #[test]
    fn smooth_surface_passes_through_the_control_points() {
        let pts = warped_points();
        for (i, j) in [(0usize, 0usize), (1, 1), (2, 1), (1, 2), (2, 2)] {
            let q = surface(&pts, 3, 3, true, i as f32, j as f32);
            let expected = pts[j * 3 + i];
            assert!((q[0] - expected[0]).abs() < 1e-5 && (q[1] - expected[1]).abs() < 1e-5, "({i},{j}) {q:?} {expected:?}");
        }
        // Linear mode does too, and both leave a regular grid regular.
        for smooth in [false, true] {
            let q = surface(&regular_grid(4, 3), 4, 3, smooth, 1.5, 0.5);
            assert!((q[0] - 0.5).abs() < 1e-5 && (q[1] - 0.25).abs() < 1e-5, "{q:?}");
        }
    }

    #[test]
    fn inconsistent_points_fall_back_to_a_usable_grid() {
        let (p, bad) = effective_points(&regular_grid(3, 3), 3, 3);
        assert!(!bad && p.len() == 9);
        // 4 points for a 3x3 request: resampled from the 2x2 grid.
        let (p, bad) = effective_points(&regular_grid(2, 2), 3, 3);
        assert!(bad && p.len() == 9 && (p[4][0] - 0.5).abs() < 1e-6);
        // No grid shape has 7 points: regular grid.
        let (p, bad) = effective_points(&[[0.0; 2]; 7], 3, 3);
        assert!(bad && p == regular_grid(3, 3));
        let (p, bad) = effective_points(&[], 3, 2);
        assert!(bad && p.len() == 6);
    }

    fn gradient(g: &mut History) -> NodeId {
        let s = add_node(g, "texture.shader");
        param(g, s, "code", ParamValue::Text("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(uv.x, uv.y, 0.5, 1.0); }".into()));
        s
    }

    fn warp(g: &mut History, source: NodeId, points: Vec<[f32; 2]>) -> NodeId {
        let n = add_node(g, "texture.grid_warp");
        link(g, source, n, "input");
        param(g, n, "points", ParamValue::Points(points));
        n
    }

    #[test]
    fn default_grid_reproduces_the_image() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = gradient(&mut g);
        let n = add_node(&mut g, "texture.grid_warp");
        link(&mut g, c, n, "input");
        e.evaluate(g.graph(), 0.0, &[c, n]).unwrap();
        assert_eq!(e.error(n), None);
        assert_eq!(e.warning(n), None);
        let (src, out) = (e.read_rgba8(c).unwrap(), e.read_rgba8(n).unwrap());
        for (x, y) in [(1u32, 1u32), (10, 5), (32, 18), (50, 30), (62, 34)] {
            let (a, b) = (src.get_pixel(x, y).0, out.get_pixel(x, y).0);
            assert!((0..4).all(|i| (i32::from(a[i]) - i32::from(b[i])).abs() <= 3), "({x},{y}) {a:?} {b:?}");
        }
        // Smooth interpolation keeps the identity too.
        param(&mut g, n, "interpolation", ParamValue::Int(1));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let out = e.read_rgba8(n).unwrap();
        let (a, b) = (src.get_pixel(20, 10).0, out.get_pixel(20, 10).0);
        assert!((0..4).all(|i| (i32::from(a[i]) - i32::from(b[i])).abs() <= 3), "{a:?} {b:?}");
    }

    #[test]
    fn moving_a_point_moves_the_image_locally() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = gradient(&mut g);
        let n = warp(&mut g, c, warped_points());
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        let img = e.read_rgba8(n).unwrap();
        // The center of the source (uv 0.5, 0.5: red and green 128) now lands on (0.7, 0.3).
        let (x, y) = ((0.7f32 * 64.0) as u32, (0.3f32 * 36.0) as u32);
        let p = img.get_pixel(x, y).0;
        assert!(p[3] == 255 && (i32::from(p[0]) - 128).abs() < 16 && (i32::from(p[1]) - 128).abs() < 16, "{p:?}");
        // Far from the moved point (a corner), the image is unchanged.
        let corner = img.get_pixel(1, 1).0;
        assert!(corner[0] < 12 && corner[1] < 12, "{corner:?}");
    }

    #[test]
    fn a_shrunk_grid_masks_the_outside() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = gradient(&mut g);
        let pts = regular_grid(3, 3).into_iter().map(|[x, y]| [0.25 + x * 0.5, 0.25 + y * 0.5]).collect();
        let n = warp(&mut g, c, pts);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let img = e.read_rgba8(n).unwrap();
        assert_eq!(img.get_pixel(2, 2).0[3], 0);
        assert!(img.get_pixel(32, 18).0[3] > 250);
        // Without the mask the source shows through outside.
        param(&mut g, n, "mask", ParamValue::Bool(false));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert!(e.read_rgba8(n).unwrap().get_pixel(2, 2).0[3] > 250);
    }

    #[test]
    fn a_grid_of_the_wrong_size_does_not_crash_and_warns() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = gradient(&mut g);
        // 3x3 requested, 7 points stored (a hand edited file).
        let n = warp(&mut g, c, vec![[0.1, 0.1]; 7]);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        assert!(e.warning(n).is_some());
        // Empty list too.
        param(&mut g, n, "points", ParamValue::Points(vec![]));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        assert!(e.read_rgba8(n).unwrap().get_pixel(32, 18).0[3] > 250);
    }
}
