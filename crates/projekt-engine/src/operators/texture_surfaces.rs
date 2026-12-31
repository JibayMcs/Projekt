//! `texture.surfaces`: every mapping surface of an output in a single node (see
//! `projekt_graph::surfaces` for the model, `docs/dev/td/surfaces.md` for the design).
//!
//! The surfaces are drawn from bottom to top into one accumulation texture (premultiplied
//! alpha, 16-bit float), each as the rectangle around it, in a single render pass:
//! - a quad, a triangle or an ellipse is mapped back to its source by the inverse homography, with
//!   the same samples per pixel as `texture.corner_pin`;
//! - a polygon is cut out by its signed distance;
//! - a grid reads a displacement map drawn with the mesh pass of `texture.grid_warp`. All the
//!   grids that do not overlap share one map.
//!
//! The pass is cut only when it must be: a grid that overlaps a grid of the same map, or a surface
//! whose blend mode reads the image below it (the blend unit does normal, add and screen) and that
//! overlaps something drawn in the same pass. The rectangle below it is then copied first. A last
//! pass writes the output in straight alpha.
//!
//! The geometry is prepared again only when the list or the size changes: opacities driven by
//! channels only rewrite one buffer.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use projekt_graph::TextureFormat;
use projekt_graph::surfaces::{Blend, Homography, SOURCES, Shape, Surface, apply, inverse, parse_surfaces};
use wgpu::util::DeviceExt;

use super::texture_grid_warp::{MeshBuffers, MeshVertex, build_mesh, draw_displacement, surface};
use crate::bindings::{Binding, BindingKind, bind_group, bind_group_layout};
use crate::{Context, NodeTexture, OpResult, Operator, Params, Uniforms, header, operator};

/// Vertices of all the grids together, at most: beyond, their meshes get coarser.
const MESH_BUDGET: usize = 1 << 18;
/// Mesh subdivisions per grid cell, from the default of `texture.grid_warp` down.
const SUBDIVISIONS: [usize; 5] = [16, 8, 4, 2, 1];
/// Corners of the polygon that stands for an ellipse when its edge is softened.
const ELLIPSE_CORNERS: usize = 64;
/// Points per cell of the outline of a smooth grid.
const SMOOTH_OUTLINE: usize = 4;

const SHAPE_POLYGON: u32 = 3;
const SHAPE_GRID: u32 = 4;

const FORMAT: TextureFormat = TextureFormat::Rgba16Float;

const SHADER: &str = r#"
struct Surface {
    // Rows of the homography from the output to the local coordinates, then to the source.
    to_local: array<vec4<f32>, 3>,
    to_source: array<vec4<f32>, 3>,
    // Drawn rectangle, in pixels: left, top, right, bottom.
    rect: vec4<f32>,
    // Opacity, width of the soft edge in pixels.
    look: vec4<f32>,
    // Shape, source input (from 0), blend mode, samples per axis.
    kind: vec4<u32>,
    // First point and number of points of the outline.
    outline: vec4<u32>,
};

@group(0) @binding(0) var<uniform> size: vec4<f32>;
@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var<storage, read> surfaces: array<Surface>;
@group(0) @binding(3) var<storage, read> outline_points: array<vec2<f32>>;
@group(0) @binding(4) var warped: texture_2d<f32>;
@group(0) @binding(5) var backdrop: texture_2d<f32>;
@group(0) @binding(6) var input_1: texture_2d<f32>;
@group(0) @binding(7) var input_2: texture_2d<f32>;
@group(0) @binding(8) var input_3: texture_2d<f32>;
@group(0) @binding(9) var input_4: texture_2d<f32>;
@group(0) @binding(10) var input_5: texture_2d<f32>;
@group(0) @binding(11) var input_6: texture_2d<f32>;
@group(0) @binding(12) var input_7: texture_2d<f32>;
@group(0) @binding(13) var input_8: texture_2d<f32>;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) index: u32,
};

@vertex
fn vs(@builtin(vertex_index) v: u32, @builtin(instance_index) index: u32) -> VOut {
    var corners = array<vec2<f32>, 6>(vec2(0.0, 0.0), vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(1.0, 0.0), vec2(1.0, 1.0), vec2(0.0, 1.0));
    var o: VOut;
    o.index = index;
    let r = surfaces[index].rect;
    let p = mix(r.xy, r.zw, corners[v]) / size.xy;
    o.pos = vec4<f32>(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
    if (surfaces[index].look.x <= 0.0) {
        o.pos = vec4<f32>(0.0, 0.0, 0.0, 1.0); // flat triangles: nothing drawn
    }
    return o;
}

fn project(m: array<vec4<f32>, 3>, p: vec2<f32>) -> vec3<f32> {
    let h = vec3<f32>(p, 1.0);
    return vec3<f32>(dot(m[0].xyz, h), dot(m[1].xyz, h), dot(m[2].xyz, h));
}

fn sample_source(index: u32, local: vec2<f32>) -> vec4<f32> {
    let v = project(surfaces[index].to_source, local);
    let st = clamp(v.xy / v.z, vec2<f32>(0.0), vec2<f32>(1.0));
    switch surfaces[index].kind.y {
        case 0u: { return textureSampleLevel(input_1, smp, st, 0.0); }
        case 1u: { return textureSampleLevel(input_2, smp, st, 0.0); }
        case 2u: { return textureSampleLevel(input_3, smp, st, 0.0); }
        case 3u: { return textureSampleLevel(input_4, smp, st, 0.0); }
        case 4u: { return textureSampleLevel(input_5, smp, st, 0.0); }
        case 5u: { return textureSampleLevel(input_6, smp, st, 0.0); }
        case 6u: { return textureSampleLevel(input_7, smp, st, 0.0); }
        default: { return textureSampleLevel(input_8, smp, st, 0.0); }
    }
}

fn inside(shape: u32, p: vec2<f32>) -> bool {
    switch shape {
        case 1u: { return p.x >= 0.0 && p.y >= 0.0 && p.x + p.y <= 1.0; }
        case 2u: { return length(p - 0.5) <= 0.5; }
        case 3u: { return true; }
        default: { return all(p >= vec2<f32>(0.0)) && all(p <= vec2<f32>(1.0)); }
    }
}

// Distance in pixels to the outline, negative inside (even-odd rule).
fn outline_distance(index: u32, p: vec2<f32>) -> f32 {
    let first = surfaces[index].outline.x;
    let count = surfaces[index].outline.y;
    var nearest = 1e12;
    var side = 1.0;
    var a = outline_points[first + count - 1u];
    for (var i = 0u; i < count; i++) {
        let b = outline_points[first + i];
        let e = b - a;
        let w = p - a;
        let d = w - e * clamp(dot(w, e) / max(dot(e, e), 1e-12), 0.0, 1.0);
        nearest = min(nearest, dot(d, d));
        if ((a.y > p.y) != (b.y > p.y) && p.x < e.x * (p.y - a.y) / e.y + a.x) {
            side = -side;
        }
        a = b;
    }
    return side * sqrt(nearest);
}

// Same modes as texture.composite.
fn blend(mode: u32, b: vec3<f32>, s: vec3<f32>) -> vec3<f32> {
    switch mode {
        case 1u: { return b + s; }
        case 2u: { return max(b - s, vec3<f32>(0.0)); }
        case 3u: { return b * s; }
        case 4u: { return b + s - b * s; }
        case 5u: {
            let dark = 2.0 * b * s;
            let light = vec3<f32>(1.0) - 2.0 * (vec3<f32>(1.0) - b) * (vec3<f32>(1.0) - s);
            return select(light, dark, b < vec3<f32>(0.5));
        }
        case 6u: { return abs(b - s); }
        case 7u: { return max(b, s); }
        case 8u: { return min(b, s); }
        default: { return s; }
    }
}

// Straight color, alpha reduced by the coverage of the pixel.
fn surface_color(index: u32, pos: vec2<f32>) -> vec4<f32> {
    let kind = surfaces[index].kind;
    let shape = kind.x;
    if (shape == 4u) {
        // Mean of the four samples of the map in this pixel, like texture.grid_warp.
        let uv = pos / size.xy;
        let a = textureSampleLevel(warped, smp, uv, 0.0);
        if (a.z <= 1e-4) {
            return vec4<f32>(0.0);
        }
        let c = sample_source(index, uv + a.xy / a.z);
        return vec4<f32>(c.rgb, c.a * min(a.z, 1.0));
    }
    var cut = 1.0;
    if (shape == 3u) {
        cut = clamp(0.5 - outline_distance(index, pos), 0.0, 1.0);
        if (cut <= 0.0) {
            return vec4<f32>(0.0);
        }
    }
    let n = i32(kind.w);
    var sum = vec4<f32>(0.0);
    var covered = 0.0;
    for (var j = 0; j < n; j++) {
        for (var i = 0; i < n; i++) {
            let offset = (vec2<f32>(f32(i), f32(j)) + 0.5) / f32(n) - 0.5;
            let v = project(surfaces[index].to_local, (pos + offset) / size.xy);
            if (v.z <= 1e-6) {
                continue;
            }
            let local = v.xy / v.z;
            if (!inside(shape, local)) {
                continue;
            }
            sum += sample_source(index, clamp(local, vec2<f32>(0.0), vec2<f32>(1.0)));
            covered += 1.0;
        }
    }
    if (covered < 0.5) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(sum.rgb / covered, sum.a / f32(n * n) * cut);
}

@fragment
fn fs(in: VOut) -> @location(0) vec4<f32> {
    let index = in.index;
    let look = surfaces[index].look;
    let color = surface_color(index, in.pos.xy);
    var alpha = color.a * look.x;
    if (look.y > 0.0 && alpha > 0.0) {
        alpha *= smoothstep(0.0, look.y, abs(outline_distance(index, in.pos.xy)));
    }
    if (alpha <= 0.0) {
        discard;
    }
    let mode = surfaces[index].kind.z;
    if (mode == 0u) {
        return vec4<f32>(color.rgb * alpha, alpha);
    }
    // The blend unit is off: this is the final value of the pixel.
    let below = textureLoad(backdrop, vec2<i32>(in.pos.xy), 0);
    let mixed = blend(mode, below.rgb / max(below.a, 1e-6), color.rgb);
    let rgb = (1.0 - alpha) * below.rgb + alpha * ((1.0 - below.a) * color.rgb + below.a * mixed);
    return vec4<f32>(rgb, alpha + below.a * (1.0 - alpha));
}
"#;

/// Last pass: premultiplied to straight alpha.
const RESOLVE: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let c = textureLoad(accumulated, vec2<i32>(in.pos.xy), 0);
    if (c.a <= 0.0) {
        return vec4<f32>(0.0);
    }
    return vec4<f32>(c.rgb / c.a, c.a);
}
"#;

/// `Surface` of the shader.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
struct GpuSurface {
    to_local: [[f32; 4]; 3],
    to_source: [[f32; 4]; 3],
    rect: [f32; 4],
    look: [f32; 4],
    kind: [u32; 4],
    outline: [u32; 4],
}

fn gpu_rows(m: &Homography) -> [[f32; 4]; 3] {
    m.map(|r| [r[0] as f32, r[1] as f32, r[2] as f32, 0.0])
}

/// How the blend unit combines a surface with what is below.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Over,
    Add,
    Screen,
    /// The shader computed the final value from a copy of the image below.
    Replace,
}

/// Rectangle in pixels: left, top, right, bottom.
type Rect = [u32; 4];

fn overlap(a: &Rect, b: &Rect) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// What the planning of the passes needs to know of a surface.
struct Item {
    rect: Rect,
    grid: bool,
    blend: Blend,
}

/// Surfaces drawn in one render pass, after the copies of the image below that they read.
#[derive(Debug, PartialEq)]
struct Pass {
    items: Range<usize>,
    copies: Vec<Rect>,
}

/// Cuts the list into as few passes as possible (see the module documentation), and tells how
/// each surface is blended. A surface with nothing below it is drawn as a normal one, which is what
/// every mode gives over a transparent image; so the first pass never has a copy.
fn plan_passes(items: &[Item]) -> (Vec<Pass>, Vec<Unit>) {
    let mut passes: Vec<Pass> = vec![];
    let mut units = Vec::with_capacity(items.len());
    let (mut start, mut copies) = (0, vec![]);
    for (i, item) in items.iter().enumerate() {
        let covers = |range: Range<usize>| items[range].iter().any(|o| overlap(&o.rect, &item.rect));
        let unit = match item.blend {
            Blend::Normal => Unit::Over,
            Blend::Add => Unit::Add,
            Blend::Screen => Unit::Screen,
            _ if covers(0..i) => Unit::Replace,
            _ => Unit::Over,
        };
        let same_map = item.grid && items[start..i].iter().any(|o| o.grid && overlap(&o.rect, &item.rect));
        if same_map || (unit == Unit::Replace && covers(start..i)) {
            passes.push(Pass { items: start..i, copies: std::mem::take(&mut copies) });
            start = i;
        }
        if unit == Unit::Replace {
            copies.push(item.rect);
        }
        units.push(unit);
    }
    if start < items.len() {
        passes.push(Pass { items: start..items.len(), copies });
    }
    (passes, units)
}

/// Pixels to draw for a box in normalized coordinates: one more on each side for the antialiased
/// edge, cut to the image. `None` outside of it.
fn pixel_rect([x0, y0, x1, y1]: [f32; 4], width: u32, height: u32) -> Option<Rect> {
    let low = |v: f32, n: u32| (v * n as f32 - 1.0).floor().clamp(0.0, n as f32) as u32;
    let high = |v: f32, n: u32| (v * n as f32 + 1.0).ceil().clamp(0.0, n as f32) as u32;
    let r = [low(x0, width), low(y0, height), high(x1, width), high(y1, height)];
    (r[0] < r[2] && r[1] < r[3]).then_some(r)
}

/// Outline of a surface in normalized coordinates, for the distances to its edge.
fn outline(s: &Surface, forward: Option<&Homography>) -> Vec<[f32; 2]> {
    match (s.shape, forward) {
        (Shape::Ellipse, Some(h)) => (0..ELLIPSE_CORNERS)
            .map(|i| {
                let (sin, cos) = (std::f64::consts::TAU * i as f64 / ELLIPSE_CORNERS as f64).sin_cos();
                apply(h, [0.5 + 0.5 * cos, 0.5 + 0.5 * sin]).map(|v| v as f32)
            })
            .collect(),
        (Shape::Grid, _) => {
            let steps = if s.smooth { SMOOTH_OUTLINE } else { 1 };
            let (w, h) = (s.cols - 1, s.rows - 1);
            let at = |x: f32, y: f32| surface(&s.points, s.cols, s.rows, s.smooth, x, y);
            let along = |n: usize| (0..n * steps).map(move |i| i as f32 / steps as f32);
            let (right, bottom) = (w as f32, h as f32);
            along(w)
                .map(|x| at(x, 0.0))
                .chain(along(h).map(|y| at(right, y)))
                .chain(along(w).map(|x| at(right - x, bottom)))
                .chain(along(h).map(|y| at(0.0, bottom - y)))
                .collect()
        }
        _ => s.points.clone(),
    }
}

/// Homographies of a surface for the shader (output to local, local to source), and the forward
/// one. `None` for a folded or flat surface.
fn homographies(s: &Surface) -> Option<(Homography, Homography, Option<Homography>)> {
    let to_source = s.source_homography()?;
    if s.shape == Shape::Grid {
        return Some(([[0.0; 3]; 3], to_source, None));
    }
    let forward = s.output_homography()?;
    let center = if s.shape == Shape::Polygon {
        let [x0, y0, x1, y1] = s.bounds().map(f64::from);
        [(x0 + x1) / 2.0, (y0 + y1) / 2.0]
    } else {
        let n = s.points.len() as f64;
        s.points.iter().fold([0.0; 2], |c, p| [c[0] + f64::from(p[0]) / n, c[1] + f64::from(p[1]) / n])
    };
    let mut back = inverse(&forward, center)?;
    // `w` is 1 at the center: the threshold of the shader does not depend on the size of the surface.
    let w = back[2][0] * center[0] + back[2][1] * center[1] + back[2][2];
    back.iter_mut().flatten().for_each(|v| *v /= w);
    Some((back, to_source, Some(forward)))
}

/// What a plan was made for.
#[derive(Clone, PartialEq)]
struct PlanKey {
    text: String,
    size: [u32; 2],
    taps: u32,
}

/// A pass ready to be drawn.
struct GpuPass {
    mesh: Option<MeshBuffers>,
    copies: Vec<Rect>,
    /// Surfaces that follow each other with the same blending.
    runs: Vec<(Unit, Range<u32>)>,
}

/// Everything that depends on the list of surfaces and on the output size, but not on the channels.
struct Plan {
    key: PlanKey,
    /// Index in the list of each drawn surface.
    drawn: Vec<usize>,
    /// Data of the shader, as last written to `buffer`.
    data: Vec<GpuSurface>,
    buffer: wgpu::Buffer,
    outlines: wgpu::Buffer,
    size: wgpu::Buffer,
    passes: Vec<GpuPass>,
    /// Names of the folded or flat surfaces, left out.
    folded: Vec<String>,
}

impl Plan {
    fn new(device: &wgpu::Device, key: PlanKey, surfaces: &[Surface]) -> Self {
        let [width, height] = key.size;
        let shown = || surfaces.iter().enumerate().filter(|(_, s)| s.shown());
        let vertices = |sub: usize| shown().filter(|(_, s)| s.shape == Shape::Grid).map(|(_, s)| ((s.cols - 1) * sub + 1) * ((s.rows - 1) * sub + 1)).sum::<usize>();
        let subdivision = SUBDIVISIONS.into_iter().find(|s| vertices(*s) <= MESH_BUDGET).unwrap_or(1);

        let (mut drawn, mut data, mut items, mut folded) = (vec![], vec![], vec![], vec![]);
        let mut meshes: Vec<Option<(Vec<MeshVertex>, Vec<u32>)>> = vec![];
        let mut points: Vec<[f32; 2]> = vec![];
        for (i, s) in shown() {
            let Some((to_local, to_source, forward)) = homographies(s) else {
                folded.push(if s.name.is_empty() { format!("#{}", i + 1) } else { s.name.clone() });
                continue;
            };
            let grid = s.shape == Shape::Grid;
            let mesh = grid.then(|| build_mesh(&s.points, s.cols, s.rows, s.smooth, subdivision));
            // A smooth grid goes past its control points: its box is the one of its mesh.
            let bounds = mesh.as_ref().map_or_else(
                || s.bounds(),
                |(v, _)| v.iter().fold([f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY], |b, v| {
                    let [x, y] = v.position;
                    [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
                }),
            );
            let Some(rect) = pixel_rect(bounds, width, height) else { continue };
            let first = points.len() as u32;
            if s.feather > 0.0 || s.shape == Shape::Polygon {
                points.extend(outline(s, forward.as_ref()).into_iter().map(|p| [p[0] * width as f32, p[1] * height as f32]));
            }
            let shape = match s.shape {
                Shape::Quad => 0,
                Shape::Triangle => 1,
                Shape::Ellipse => 2,
                Shape::Polygon => SHAPE_POLYGON,
                Shape::Grid => SHAPE_GRID,
            };
            data.push(GpuSurface {
                to_local: gpu_rows(&to_local),
                to_source: gpu_rows(&to_source),
                rect: rect.map(|v| v as f32),
                look: [s.opacity, s.feather * height as f32, 0.0, 0.0],
                kind: [shape, s.source - 1, 0, key.taps],
                outline: [first, points.len() as u32 - first, 0, 0],
            });
            items.push(Item { rect, grid, blend: s.blend });
            meshes.push(mesh);
            drawn.push(i);
        }

        let (passes, units) = plan_passes(&items);
        for ((d, item), unit) in data.iter_mut().zip(&items).zip(&units) {
            d.kind[2] = if *unit == Unit::Replace { item.blend as u32 } else { 0 };
        }
        let passes = passes
            .into_iter()
            .map(|pass| {
                let (mut vertices, mut indices) = (vec![], vec![]);
                for (v, i) in meshes[pass.items.clone()].iter().flatten() {
                    let base = vertices.len() as u32;
                    vertices.extend_from_slice(v);
                    indices.extend(i.iter().map(|i| i + base));
                }
                let mut runs: Vec<(Unit, Range<u32>)> = vec![];
                for i in pass.items {
                    let next = i as u32 + 1;
                    match runs.last_mut() {
                        Some((unit, range)) if *unit == units[i] => range.end = next,
                        _ => runs.push((units[i], next - 1..next)),
                    }
                }
                GpuPass { mesh: (!indices.is_empty()).then(|| MeshBuffers::new(device, &vertices, &indices)), copies: pass.copies, runs }
            })
            .collect();

        // An empty buffer cannot be bound.
        if points.is_empty() {
            points.push([0.0; 2]);
        }
        let init = |bytes: &[u8], usage| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("projekt.surfaces"), contents: bytes, usage });
        let filler = [GpuSurface::default()];
        let contents = if data.is_empty() { &filler[..] } else { &data[..] };
        Self {
            buffer: init(bytemuck::cast_slice(contents), wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST),
            outlines: init(bytemuck::cast_slice(&points), wgpu::BufferUsages::STORAGE),
            size: init(bytemuck::bytes_of(&[width as f32, height as f32, 0.0, 0.0]), wgpu::BufferUsages::UNIFORM),
            key,
            drawn,
            data,
            passes,
            folded,
        }
    }

    /// Applies the channels: only the opacities change.
    fn set_opacities(&mut self, queue: &wgpu::Queue, surfaces: &[Surface], channels: &[(String, f32)], by_rank: bool) {
        let mut changed = false;
        for (d, &i) in self.data.iter_mut().zip(&self.drawn) {
            let gain = channel_gain(channels, by_rank, &surfaces[i].name, i);
            let opacity = surfaces[i].opacity * gain;
            changed |= std::mem::replace(&mut d.look[0], opacity) != opacity;
        }
        if changed {
            queue.write_buffer(&self.buffer, 0, bytemuck::cast_slice(&self.data));
        }
    }
}

/// Factor applied to the opacity of the surface at `index` (0 at the bottom), from 0 to 1. By
/// name: the channel named like the surface, else like its number (`1` for the first one). By
/// rank: the channel at the same place in the list. 1 without such a channel.
fn channel_gain(channels: &[(String, f32)], by_rank: bool, name: &str, index: usize) -> f32 {
    let value = if by_rank {
        channels.get(index).map(|c| c.1)
    } else {
        let named = |n: &str| channels.iter().find(|c| c.0 == n).map(|c| c.1);
        named(name).filter(|_| !name.is_empty()).or_else(|| named(&(index + 1).to_string()))
    };
    value.filter(|v| v.is_finite()).unwrap_or(1.0).clamp(0.0, 1.0)
}

struct Pipelines {
    layout: wgpu::BindGroupLayout,
    over: wgpu::RenderPipeline,
    add: wgpu::RenderPipeline,
    screen: wgpu::RenderPipeline,
    replace: wgpu::RenderPipeline,
}

/// Bindings of [`SHADER`].
fn binding_kinds() -> Vec<BindingKind> {
    let mut kinds = vec![BindingKind::Uniform, BindingKind::Sampler, BindingKind::Storage { read_only: true }, BindingKind::Storage { read_only: true }];
    // Displacement map, image below, sources.
    kinds.resize(6 + SOURCES as usize, BindingKind::FilterableTexture);
    kinds
}

impl Pipelines {
    fn new(device: &wgpu::Device) -> Self {
        const NAME: &str = "texture.surfaces";
        let layout = bind_group_layout(device, NAME, &binding_kinds(), wgpu::ShaderStages::VERTEX_FRAGMENT);
        let pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some(NAME), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(NAME), source: wgpu::ShaderSource::Wgsl(SHADER.into()) });
        // Premultiplied colors: `source + below * factor`, the alpha being always composited over.
        let pipeline = |color: Option<wgpu::BlendFactor>| {
            let component = |dst_factor| wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor, operation: wgpu::BlendOperation::Add };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(NAME),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState { module: &module, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: crate::operator::wgpu_format(FORMAT),
                        blend: color.map(|c| wgpu::BlendState { color: component(c), alpha: component(wgpu::BlendFactor::OneMinusSrcAlpha) }),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        Self {
            over: pipeline(Some(wgpu::BlendFactor::OneMinusSrcAlpha)),
            add: pipeline(Some(wgpu::BlendFactor::One)),
            screen: pipeline(Some(wgpu::BlendFactor::OneMinusSrc)),
            replace: pipeline(None),
            layout,
        }
    }

    fn of(&self, unit: Unit) -> &wgpu::RenderPipeline {
        match unit {
            Unit::Over => &self.over,
            Unit::Add => &self.add,
            Unit::Screen => &self.screen,
            Unit::Replace => &self.replace,
        }
    }
}

type Parsed = Result<Rc<Vec<Surface>>, String>;

#[derive(Default)]
struct Surfaces {
    /// Last text read and its content: it is asked twice per frame.
    parsed: RefCell<Option<(String, Parsed)>>,
    pipelines: Option<Pipelines>,
    plan: Option<Plan>,
    /// Image being composited, in premultiplied alpha.
    accumulated: Option<NodeTexture>,
    /// Displacement map of the grids (twice the output size), only with grids.
    map: Option<NodeTexture>,
    /// Copy of the image below, only with the blend modes that read it.
    backdrop: Option<(wgpu::Texture, wgpu::TextureView)>,
    warning: Option<String>,
}

impl Surfaces {
    fn surfaces(&self, text: &str) -> Parsed {
        let mut parsed = self.parsed.borrow_mut();
        match parsed.as_ref() {
            Some((t, result)) if t == text => result.clone(),
            _ => {
                let result = parse_surfaces(text).map(Rc::new);
                *parsed = Some((text.to_string(), result.clone()));
                result
            }
        }
    }
}

/// Inputs read by the visible surfaces, by number from 1.
fn used_sources(surfaces: &[Surface]) -> impl Iterator<Item = u32> {
    (1..=SOURCES).filter(|n| surfaces.iter().any(|s| s.shown() && s.source == *n))
}

fn port(source: u32) -> String {
    format!("input_{source}")
}

fn copy_rect(encoder: &mut wgpu::CommandEncoder, from: &wgpu::Texture, to: &wgpu::Texture, r: Rect) {
    let at = |texture| wgpu::TexelCopyTextureInfo { texture, mip_level: 0, origin: wgpu::Origin3d { x: r[0], y: r[1], z: 0 }, aspect: wgpu::TextureAspect::All };
    encoder.copy_texture_to_texture(at(from), at(to), wgpu::Extent3d { width: r[2] - r[0], height: r[3] - r[1], depth_or_array_layers: 1 });
}

impl Operator for Surfaces {
    /// The sources of the visible surfaces, and the channels. A list in error reads nothing.
    fn needed_inputs(&self, params: &Params<'_>) -> Option<Vec<String>> {
        let mut ports = vec!["channels".to_string()];
        if let Ok(surfaces) = self.surfaces(&params.text("surfaces")) {
            ports.extend(used_sources(&surfaces).map(port));
        }
        Some(ports)
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        self.warning = None;
        let output = ctx.output_texture()?;
        let text = ctx.params.text("surfaces");
        let surfaces = self.surfaces(&text)?;
        let taps = match ctx.params.int("quality") {
            0 => 1,
            1 => 2,
            _ => 4,
        };
        let key = PlanKey { text, size: [output.width, output.height], taps };
        if self.plan.as_ref().is_none_or(|p| p.key != key) {
            self.plan = Some(Plan::new(ctx.device, key, &surfaces));
        }
        let plan = self.plan.as_mut().expect("plan made above");
        plan.set_opacities(ctx.queue, &surfaces, ctx.channels("channels"), ctx.params.int("channel_mode") == 1);

        let unlinked: Vec<String> = used_sources(&surfaces).filter(|n| ctx.input(&port(*n)).is_none()).map(|n| n.to_string()).collect();
        let mut warnings = vec![];
        if !plan.folded.is_empty() {
            warnings.push(projekt_i18n::t!("engine.texture.surfaces.folded", names = plan.folded.join(", ")));
        }
        if !unlinked.is_empty() {
            warnings.push(projekt_i18n::t!("engine.texture.surfaces.unlinked", ports = unlinked.join(", ")));
        }
        self.warning = (!warnings.is_empty()).then(|| warnings.join(" ; "));

        if plan.passes.is_empty() {
            ctx.clear(&output.view, [0.0; 4]);
            return Ok(OpResult::Image);
        }

        let sized = |t: &Option<NodeTexture>, w: u32, h: u32| t.as_ref().is_some_and(|t| (t.width, t.height) == (w, h));
        if !sized(&self.accumulated, output.width, output.height) {
            self.accumulated = Some(ctx.create_texture(output.width, output.height, FORMAT));
            self.backdrop = None;
        }
        let accumulated = self.accumulated.as_ref().expect("created above");
        if plan.passes.iter().any(|p| p.mesh.is_some()) {
            // Four samples per pixel, as long as the GPU allows such a texture.
            let limit = ctx.device.limits().max_texture_dimension_2d;
            let scale = if output.width.max(output.height) * 2 <= limit { 2 } else { 1 };
            if !sized(&self.map, output.width * scale, output.height * scale) {
                self.map = Some(ctx.create_texture(output.width * scale, output.height * scale, FORMAT));
            }
        } else {
            self.map = None;
        }
        if plan.passes.iter().all(|p| p.copies.is_empty()) {
            self.backdrop = None;
        } else if self.backdrop.is_none() {
            let texture = ctx.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("projekt.surfaces.backdrop"),
                size: accumulated.texture.size(),
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: crate::operator::wgpu_format(FORMAT),
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let view = texture.create_view(&Default::default());
            self.backdrop = Some((texture, view));
        }

        let pipelines = self.pipelines.get_or_insert_with(|| Pipelines::new(ctx.device));
        // An input no surface shows was not evaluated: it is not read, even if it is linked.
        let empty = ctx.view_or_empty("");
        let mut views = vec![empty.clone(); 2 + SOURCES as usize];
        if let Some(map) = &self.map {
            views[0] = map.view.clone();
        }
        if let Some((_, view)) = &self.backdrop {
            views[1] = view.clone();
        }
        for n in used_sources(&surfaces) {
            views[1 + n as usize] = ctx.view_or_empty(&port(n));
        }
        let mut bindings = vec![Binding::UniformBuffer(&plan.size), Binding::Sampler(ctx.sampler()), Binding::Storage(&plan.buffer), Binding::Storage(&plan.outlines)];
        bindings.extend(views.iter().map(Binding::Texture));
        let group = bind_group(ctx.device, &pipelines.layout, &binding_kinds(), &bindings);

        for (i, pass) in plan.passes.iter().enumerate() {
            if let (Some(mesh), Some(map)) = (&pass.mesh, &self.map) {
                draw_displacement(ctx, map, mesh, false)?;
            }
            if let Some((backdrop, _)) = &self.backdrop {
                for r in &pass.copies {
                    copy_rect(ctx.encoder, &accumulated.texture, backdrop, *r);
                }
            }
            let load = if i == 0 { wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT) } else { wgpu::LoadOp::Load };
            let mut render = ctx.encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("projekt.surfaces"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &accumulated.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load, store: wgpu::StoreOp::Store },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            render.set_bind_group(0, &group, &[]);
            for (unit, range) in &pass.runs {
                render.set_pipeline(pipelines.of(*unit));
                render.draw(0..6, range.clone());
            }
        }

        let resolve = ctx.pipeline("texture.surfaces.resolve", &["accumulated"], || format!("{}{}", header(&["accumulated"]), RESOLVE))?;
        ctx.draw(&resolve, &output.view, &Uniforms::default(), &[&accumulated.view]);
        Ok(OpResult::Image)
    }

    fn warning(&self) -> Option<String> {
        self.warning.clone()
    }

    fn gpu_bytes(&self) -> u64 {
        let pixels = |w: u32, h: u32| u64::from(w) * u64::from(h) * 8;
        let texture = |t: &Option<NodeTexture>| t.as_ref().map_or(0, |t| pixels(t.width, t.height));
        let meshes: u64 = self.plan.iter().flat_map(|p| &p.passes).filter_map(|p| p.mesh.as_ref()).map(MeshBuffers::bytes).sum();
        texture(&self.accumulated) + texture(&self.map) + self.backdrop.as_ref().map_or(0, |(t, _)| pixels(t.width(), t.height())) + meshes
    }
}

operator!("texture.surfaces", Surfaces);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::surfaces::{Region, add_surface, default_points, write_surfaces};
    use projekt_graph::{Graph, History, NodeId, ParamValue, regular_grid};

    const TRAPEZOID: [[f32; 2]; 4] = [[0.25, 0.0], [0.75, 0.0], [1.0, 1.0], [0.0, 1.0]];
    const FULL: [[f32; 2]; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];

    /// Fine pattern with a varying alpha: a difference of mapping or of filtering shows.
    fn pattern(g: &mut History) -> NodeId {
        let s = add_node(g, "texture.shader");
        let code = "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { \
                    let c = f32((u32(floor(uv.x * 8.0)) + u32(floor(uv.y * 8.0))) % 2u); \
                    return vec4<f32>(uv.x, uv.y, c, 0.5 + 0.5 * uv.x); }";
        param(g, s, "code", ParamValue::Text(code.into()));
        s
    }

    fn color(g: &mut History, c: [f32; 4]) -> NodeId {
        let n = add_node(g, "texture.color");
        param(g, n, "color", ParamValue::Color(c));
        n
    }

    fn quad(points: [[f32; 2]; 4]) -> Surface {
        Surface { points: points.to_vec(), ..Default::default() }
    }

    fn boxed(x0: f32, y0: f32, x1: f32, y1: f32) -> [[f32; 2]; 4] {
        [[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    }

    fn set(g: &mut History, n: NodeId, mut list: Vec<Surface>) {
        for (i, s) in list.iter_mut().enumerate() {
            s.id = i as u32 + 1;
        }
        param(g, n, "surfaces", ParamValue::Text(write_surfaces(&list)));
    }

    /// Node with these surfaces, its first input linked to `source`.
    fn node(g: &mut History, source: NodeId, list: Vec<Surface>) -> NodeId {
        let n = add_node(g, "texture.surfaces");
        link(g, source, n, "input_1");
        set(g, n, list);
        n
    }

    fn assert_same_image(e: &crate::Engine, a: NodeId, b: NodeId, tolerance: i32, what: &str) {
        let (x, y) = (e.read_rgba8(a).unwrap(), e.read_rgba8(b).unwrap());
        assert_eq!(x.dimensions(), y.dimensions());
        for ((px, py, p), q) in x.enumerate_pixels().zip(y.pixels()) {
            assert!((0..4).all(|k| (i32::from(p.0[k]) - i32::from(q.0[k])).abs() <= tolerance), "{what} ({px},{py}): {:?} {:?}", p.0, q.0);
        }
    }

    #[test]
    fn a_quad_gives_the_image_of_corner_pin() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let source = pattern(&mut g);
        let pin = add_node(&mut g, "texture.corner_pin");
        link(&mut g, source, pin, "input");
        let n = node(&mut g, source, vec![]);
        for corners in [FULL, TRAPEZOID, [[0.1, 0.2], [0.8, 0.05], [0.95, 0.9], [0.3, 0.7]], [[0.9, 0.1], [0.1, 0.1], [0.1, 0.9], [0.9, 0.9]], [[-0.5, -0.2], [1.4, 0.0], [1.2, 1.5], [0.1, 0.9]]] {
            for (port, c) in ["top_left", "top_right", "bottom_right", "bottom_left"].iter().zip(corners) {
                param(&mut g, pin, port, ParamValue::Vec2(c));
            }
            set(&mut g, n, vec![quad(corners)]);
            for quality in 0..3 {
                param(&mut g, pin, "quality", ParamValue::Int(quality));
                param(&mut g, n, "quality", ParamValue::Int(quality));
                e.evaluate(g.graph(), 0.0, &[pin, n]).unwrap();
                assert_eq!((e.error(pin), e.error(n), e.warning(n)), (None, None, None));
                assert_same_image(&e, pin, n, 2, &format!("{corners:?}, quality {quality}"));
            }
        }
    }

    #[test]
    fn a_grid_gives_the_image_of_grid_warp() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let source = pattern(&mut g);
        let warp = add_node(&mut g, "texture.grid_warp");
        link(&mut g, source, warp, "input");
        let n = node(&mut g, source, vec![]);
        let mut moved = regular_grid(3, 3);
        moved[4] = [0.7, 0.3];
        moved[1] = [0.5, 0.2];
        let shrunk = moved.iter().map(|p| p.map(|v| 0.2 + 0.6 * v)).collect();
        for points in [regular_grid(3, 3), moved, shrunk] {
            for smooth in [false, true] {
                param(&mut g, warp, "points", ParamValue::Points(points.clone()));
                param(&mut g, warp, "interpolation", ParamValue::Int(smooth.into()));
                set(&mut g, n, vec![Surface { shape: Shape::Grid, points: points.clone(), smooth, ..Default::default() }]);
                e.evaluate(g.graph(), 0.0, &[warp, n]).unwrap();
                assert_eq!((e.error(warp), e.error(n)), (None, None));
                assert_same_image(&e, warp, n, 3, &format!("{points:?}, smooth {smooth}"));
            }
        }
    }

    #[test]
    fn every_mode_blends_like_composite() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let below = pattern(&mut g);
        let above = color(&mut g, [0.3, 0.7, 0.4, 0.8]);
        let mix = add_node(&mut g, "texture.composite");
        link(&mut g, below, mix, "bottom");
        link(&mut g, above, mix, "top");
        param(&mut g, mix, "opacity", ParamValue::Float(0.6));
        let n = node(&mut g, below, vec![]);
        link(&mut g, above, n, "input_2");
        // One sample per pixel, like the composite.
        param(&mut g, n, "quality", ParamValue::Int(0));
        let modes = [Blend::Normal, Blend::Add, Blend::Subtract, Blend::Multiply, Blend::Screen, Blend::Overlay, Blend::Difference, Blend::Lighten, Blend::Darken];
        for (i, blend) in modes.into_iter().enumerate() {
            param(&mut g, mix, "mode", ParamValue::Int(i as i32));
            set(&mut g, n, vec![quad(FULL), Surface { source: 2, opacity: 0.6, blend, ..quad(FULL) }]);
            e.evaluate(g.graph(), 0.0, &[mix, n]).unwrap();
            assert_eq!(e.error(n), None);
            assert_same_image(&e, mix, n, 2, &format!("{blend:?}"));
        }
    }

    #[test]
    fn overlapping_grids_do_not_mix_their_maps() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let red = color(&mut g, [1.0, 0.0, 0.0, 1.0]);
        let green = color(&mut g, [0.0, 1.0, 0.0, 1.0]);
        let grid = |x: f32, source| Surface { shape: Shape::Grid, points: regular_grid(3, 3).into_iter().map(|p| [x + p[0] * 0.5, p[1]]).collect(), source, ..Default::default() };
        let n = node(&mut g, red, vec![grid(0.0, 1), grid(0.25, 2)]);
        link(&mut g, green, n, "input_2");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let img = e.read_rgba8(n).unwrap();
        assert_eq!(img.get_pixel(8, 18).0, [255, 0, 0, 255]);
        assert_eq!(img.get_pixel(24, 18).0, [0, 255, 0, 255], "the second grid is on top");
        assert_eq!(img.get_pixel(40, 18).0, [0, 255, 0, 255]);
        assert_eq!(img.get_pixel(60, 18).0[3], 0);
    }

    #[test]
    fn shapes_cut_the_image() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let white = color(&mut g, [1.0; 4]);
        let n = node(&mut g, white, vec![]);
        // Alpha at some points of the default shape, which fills the output.
        let cases = [
            (Shape::Triangle, [([32, 20], 255), ([4, 4], 0), ([60, 4], 0), ([32, 34], 255)]),
            (Shape::Ellipse, [([32, 18], 255), ([1, 1], 0), ([62, 34], 0), ([32, 2], 255)]),
            (Shape::Polygon, [([32, 18], 255), ([1, 1], 0), ([62, 34], 0), ([32, 1], 255)]),
        ];
        for (shape, pixels) in cases {
            set(&mut g, n, vec![Surface { shape, points: default_points(shape, 3, 3), ..Default::default() }]);
            e.evaluate(g.graph(), 0.0, &[n]).unwrap();
            assert_eq!(e.error(n), None);
            let img = e.read_rgba8(n).unwrap();
            for ([x, y], alpha) in pixels {
                assert_eq!(img.get_pixel(x, y).0[3], alpha, "{shape:?} ({x},{y})");
            }
            // The edge is antialiased.
            assert!(img.pixels().any(|p| p.0[3] > 20 && p.0[3] < 235), "{shape:?}");
        }
    }

    #[test]
    fn a_triangle_and_a_region_show_their_part_of_the_source() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let source = add_node(&mut g, "texture.shader");
        param(&mut g, source, "code", ParamValue::Text("fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { return vec4<f32>(uv.x, uv.y, 0.0, 1.0); }".into()));
        let n = node(&mut g, source, vec![Surface { region: Region::Rect([0.5, 0.0, 0.5, 0.5]), ..quad(FULL) }]);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let near = |p: [u8; 4], r: i32, g: i32| (i32::from(p[0]) - r).abs() < 6 && (i32::from(p[1]) - g).abs() < 6;
        let img = e.read_rgba8(n).unwrap();
        assert!(near(img.get_pixel(0, 0).0, 128, 0) && near(img.get_pixel(63, 35).0, 254, 126), "{:?}", img.get_pixel(63, 35));
        // The default triangle leaves the image in place.
        set(&mut g, n, vec![Surface { shape: Shape::Triangle, points: default_points(Shape::Triangle, 0, 0), ..Default::default() }]);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let p = e.read_rgba8(n).unwrap().get_pixel(32, 27).0;
        assert!(near(p, 130, 195), "{p:?}");
    }

    #[test]
    fn the_soft_edge_is_inside_the_outline() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let white = color(&mut g, [1.0; 4]);
        let n = node(&mut g, white, vec![]);
        for shape in [Shape::Quad, Shape::Ellipse, Shape::Polygon, Shape::Grid] {
            set(&mut g, n, vec![Surface { shape, feather: 0.25, points: default_points(shape, 3, 3), ..Default::default() }]);
            e.evaluate(g.graph(), 0.0, &[n]).unwrap();
            let img = e.read_rgba8(n).unwrap();
            let column: Vec<u8> = (0..18).map(|y| img.get_pixel(32, y).0[3]).collect();
            assert!(column[0] < 10 && column[4] > 60 && column[4] < 200 && column[12] == 255, "{shape:?} {column:?}");
            assert!(column.is_sorted(), "{shape:?} {column:?}");
        }
    }

    #[test]
    fn channels_drive_the_opacity_by_name_or_rank() {
        let c = |list: &[(&str, f32)]| list.iter().map(|(n, v)| (n.to_string(), *v)).collect::<Vec<_>>();
        let named = c(&[("Door", 0.25), ("2", 0.5), ("bad", f32::NAN), ("loud", 7.0)]);
        assert_eq!(channel_gain(&named, false, "Door", 0), 0.25);
        assert_eq!(channel_gain(&named, false, "Window", 1), 0.5, "by number");
        assert_eq!(channel_gain(&named, false, "Roof", 2), 1.0, "not driven");
        assert_eq!(channel_gain(&named, false, "bad", 8), 1.0);
        assert_eq!(channel_gain(&named, false, "loud", 8), 1.0);
        assert_eq!(channel_gain(&named, true, "Door", 1), 0.5);
        assert_eq!(channel_gain(&named, true, "Door", 4), 1.0);
        assert_eq!(channel_gain(&[], false, "", 0), 1.0);

        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let white = color(&mut g, [1.0; 4]);
        let left = Surface { name: "left".into(), ..quad(boxed(0.0, 0.0, 0.5, 1.0)) };
        let right = Surface { name: "value".into(), opacity: 0.5, ..quad(boxed(0.5, 0.0, 1.0, 1.0)) };
        let n = node(&mut g, white, vec![left, right]);
        let level = add_node(&mut g, "channels.constant");
        link(&mut g, level, n, "channels");
        e.evaluate(g.graph(), 0.0, &[level, n]).unwrap();
        assert_eq!(e.error(n), None);
        let published = e.channels(level).to_vec();
        let (name, value) = published.first().expect("a channel").clone();
        // The channel drives the surface that has its name, then the first one by rank.
        let left = Surface { name, ..quad(boxed(0.0, 0.0, 0.5, 1.0)) };
        let right = Surface { opacity: 0.5, ..quad(boxed(0.5, 0.0, 1.0, 1.0)) };
        for (list, mode, driven, other) in [(vec![right.clone(), left.clone()], 0, 8, 56), (vec![left, right], 1, 8, 56)] {
            set(&mut g, n, list);
            param(&mut g, n, "channel_mode", ParamValue::Int(mode));
            e.evaluate(g.graph(), 0.0, &[n]).unwrap();
            let img = e.read_rgba8(n).unwrap();
            assert!(approx_eq(img.get_pixel(driven, 18).0[3], (value.clamp(0.0, 1.0) * 255.0).round() as u8), "mode {mode}: {:?} for {value}", img.get_pixel(driven, 18));
            assert!(approx_eq(img.get_pixel(other, 18).0[3], 128), "mode {mode}");
        }
    }

    #[test]
    fn a_damaged_list_is_an_error_and_keeps_the_image() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let white = color(&mut g, [1.0; 4]);
        let n = node(&mut g, white, vec![quad(FULL)]);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        let huge = format!("[{}]", vec!["{}"; 5000].join(","));
        for text in ["[{", r#"[{"opacity": 1e39}]"#, r#"[{"id": 1}, {"id": 1}]"#, huge.as_str()] {
            param(&mut g, n, "surfaces", ParamValue::Text(text.into()));
            e.evaluate(g.graph(), 0.0, &[n]).unwrap();
            assert!(e.error(n).is_some(), "{}", &text[..text.len().min(40)]);
            assert_eq!(e.read_rgba8(n).unwrap().get_pixel(32, 18).0, [255; 4]);
        }
        // An empty list is a transparent image.
        param(&mut g, n, "surfaces", ParamValue::Text(String::new()));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        assert_eq!(e.read_rgba8(n).unwrap().get_pixel(32, 18).0, [0; 4]);
    }

    #[test]
    fn a_folded_surface_is_left_out_with_a_warning() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let white = color(&mut g, [1.0; 4]);
        let folded = Surface { name: "Porch".into(), ..quad([[0.0, 0.0], [1.0, 0.0], [0.5, 0.1], [0.0, 1.0]]) };
        let n = node(&mut g, white, vec![folded, quad(boxed(0.5, 0.0, 1.0, 1.0))]);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        assert!(e.warning(n).is_some_and(|w| w.contains("Porch")));
        let img = e.read_rgba8(n).unwrap();
        assert_eq!((img.get_pixel(5, 5).0[3], img.get_pixel(50, 18).0[3]), (0, 255));
    }

    #[test]
    fn only_the_sources_of_visible_surfaces_are_evaluated() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let sources: Vec<NodeId> = (0..4).map(|i| color(&mut g, [i as f32 / 4.0, 0.0, 0.0, 1.0])).collect();
        let on = |source: u32| Surface { source, ..quad(FULL) };
        let n = node(&mut g, sources[0], vec![on(1), Surface { visible: false, ..on(2) }, Surface { opacity: 0.0, ..on(3) }]);
        for (i, s) in sources.iter().enumerate().skip(1) {
            link(&mut g, *s, n, &format!("input_{}", i + 1));
        }
        let r = e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let walked: Vec<bool> = sources.iter().map(|s| r.recomputed.contains(s) || r.reused.contains(s)).collect();
        assert_eq!(walked, [true, false, false, false]);
        // Unlinked source: told, not an error.
        set(&mut g, n, vec![on(1), on(8)]);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        assert!(e.warning(n).is_some_and(|w| w.contains('8')));
    }

    #[test]
    fn passes_are_cut_only_when_needed() {
        let item = |x: u32, grid, blend| Item { rect: [x, 0, x + 10, 10], grid, blend };
        let ranges = |items: &[Item]| plan_passes(items).0.into_iter().map(|p| (p.items, p.copies.len())).collect::<Vec<_>>();
        assert!(ranges(&[]).is_empty());
        let (normal, multiply) = (Blend::Normal, Blend::Multiply);
        // Overlapping surfaces that the blend unit can combine, grids side by side.
        assert_eq!(ranges(&[item(0, false, normal), item(5, true, Blend::Add), item(15, true, Blend::Screen), item(3, false, normal)]), [(0..4, 0)]);
        // Overlapping grids need two maps.
        assert_eq!(ranges(&[item(0, true, normal), item(5, true, normal), item(20, true, normal)]), [(0..1, 0), (1..3, 0)]);
        // A mode that reads the image: nothing below, then something below.
        assert_eq!(ranges(&[item(0, false, multiply), item(20, false, normal)]), [(0..2, 0)]);
        assert_eq!(ranges(&[item(0, false, normal), item(20, false, normal), item(5, false, multiply), item(25, false, multiply)]), [(0..2, 0), (2..4, 2)]);
        assert_eq!(ranges(&[item(0, false, normal), item(5, false, multiply), item(8, false, multiply)]), [(0..1, 0), (1..2, 1), (2..3, 1)]);
    }

    #[test]
    fn the_largest_list_of_grids_stays_within_the_mesh_budget() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let white = color(&mut g, [1.0; 4]);
        let mut list = vec![];
        while add_surface(&mut list, Shape::Grid, "").is_some() {}
        for s in &mut list {
            (s.cols, s.rows, s.points) = (17, 17, regular_grid(17, 17));
        }
        let n = node(&mut g, white, list);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        assert_eq!(e.read_rgba8(n).unwrap().get_pixel(32, 18).0, [255; 4]);
    }

    /// GPU cost in 1080p, printed (see `docs/dev/td/surfaces.md`). Run it alone:
    /// `cargo test -p projekt-engine surfaces_cost -- --ignored --nocapture`.
    #[test]
    #[ignore = "measurement"]
    fn surfaces_cost_in_1080p() {
        let Some(mut e) = exclusive_engine() else { return };
        if !e.gpu_timing_available() {
            eprintln!("GPU timestamps not available: cost not measured");
            return;
        }
        e.set_resolution(1920, 1080);
        let mut g = History::new(Graph::new());
        let source = pattern(&mut g);
        let n = node(&mut g, source, vec![]);
        // `side` x `side` surfaces side by side, slightly in perspective.
        let facade = |side: usize, shape: Shape, blend: Blend| -> Vec<Surface> {
            let cell = 1.0 / side as f32;
            (0..side * side)
                .map(|i| {
                    let at = [(i % side) as f32 * cell, (i / side) as f32 * cell];
                    let points = default_points(shape, 3, 3).into_iter().map(|[x, y]| [at[0] + cell * (0.05 + 0.9 * x - 0.1 * x * y), at[1] + cell * (0.05 + 0.9 * y)]);
                    Surface { shape, blend, points: points.collect(), ..Default::default() }
                })
                .collect()
        };
        let stacked = |count: usize, blend: Blend| vec![Surface { opacity: 0.5, blend, ..quad(FULL) }; count];
        let mut cases: Vec<(String, Vec<Surface>)> = vec![];
        for side in [1, 4, 8] {
            for shape in [Shape::Quad, Shape::Ellipse, Shape::Polygon, Shape::Grid] {
                cases.push((format!("{} x {shape:?}", side * side), facade(side, shape, Blend::Normal)));
            }
        }
        let mut soft = facade(8, Shape::Quad, Blend::Normal);
        soft.iter_mut().for_each(|s| s.feather = 0.02);
        cases.push(("64 soft Quad".into(), soft));
        for count in [16, 64] {
            cases.push((format!("{count} full screen Quad stacked"), stacked(count, Blend::Normal)));
            cases.push((format!("{count} full screen Quad stacked, multiply"), stacked(count, Blend::Multiply)));
        }
        for (name, list) in cases {
            set(&mut g, n, list);
            for quality in [0, 2] {
                param(&mut g, n, "quality", ParamValue::Int(quality));
                let mut costs = vec![];
                for i in 0..80 {
                    // The source changes each time, so that the node is recomputed.
                    param(&mut g, source, "p1", ParamValue::Float(i as f32 / 80.0));
                    e.evaluate(g.graph(), 0.0, &[n]).unwrap();
                    let _ = e.device().poll(wgpu::PollType::wait_indefinitely());
                    costs.extend(e.gpu_cost(n).filter(|_| i >= 10).map(|c| c.as_secs_f64() * 1e3));
                }
                assert_eq!(e.error(n), None);
                costs.sort_by(f64::total_cmp);
                // Another program on the GPU only adds time: the lowest value is the cost of the node.
                eprintln!("{name}, quality {quality}: {:.3} ms (lowest), {:.3} ms (median)", costs[0], costs[costs.len() / 2]);
            }
        }
    }
}
