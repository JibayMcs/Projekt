//! `texture.mask_shape`: drawn mask. A closed polygon, optionally smoothed into a closed
//! Catmull-Rom curve through the points, is rasterized on the GPU from its signed distance.
//!
//! - Linked `input`: the image with its alpha multiplied by the mask (straight alpha, colors
//!   untouched, like `texture.mask`). Not linked: the mask alone (white, alpha = mask).
//! - Inside rule: even-odd (a point is inside if a ray crosses the outline an odd number of
//!   times). A self-intersecting polygon therefore has holes where its loops overlap.
//! - Edge: the signed distance to the outline (positive inside, in pixels) is turned into a
//!   coverage ramp. The ramp is one pixel wide with `feather` 0 (antialiased edge), and
//!   `2 * feather * height` pixels wide centered on the outline otherwise.
//! - Fewer than 3 points: empty mask (nothing selected); `invert` then selects everything.
//! - The curve is sampled into segments on the CPU, only when the points or `smooth` change.

use crate::{Binding, BindingKind, Context, OpResult, Operator, operator};

/// Largest number of sampled outline vertices sent to the GPU.
const MAX_SAMPLES: usize = 4096;
/// Largest number of subdivisions of a curve segment.
const MAX_SUBDIVISIONS: usize = 16;

/// Vertices of the outline: the polygon itself with `smooth` 0, the closed Catmull-Rom curve
/// through the points with `smooth` 1, a blend of both in between. Coordinates are unchanged
/// (normalized image space).
pub fn outline(points: &[[f32; 2]], smooth: f32) -> Vec<[f32; 2]> {
    let n = points.len();
    if n < 3 {
        return Vec::new();
    }
    if smooth <= 0.0 {
        return points.to_vec();
    }
    let steps = (MAX_SAMPLES / n).clamp(1, MAX_SUBDIVISIONS);
    let mut out = Vec::with_capacity(n * steps);
    for i in 0..n {
        let p0 = points[(i + n - 1) % n];
        let p1 = points[i];
        let p2 = points[(i + 1) % n];
        let p3 = points[(i + 2) % n];
        for s in 0..steps {
            let t = s as f32 / steps as f32;
            let (t2, t3) = (t * t, t * t * t);
            let mut v = [0.0; 2];
            for k in 0..2 {
                let curve = 0.5
                    * ((2.0 * p1[k])
                        + (-p0[k] + p2[k]) * t
                        + (2.0 * p0[k] - 5.0 * p1[k] + 4.0 * p2[k] - p3[k]) * t2
                        + (-p0[k] + 3.0 * p1[k] - 3.0 * p2[k] + p3[k]) * t3);
                let line = p1[k] + (p2[k] - p1[k]) * t;
                v[k] = line + (curve - line) * smooth;
            }
            out.push(v);
        }
    }
    out
}

const SHADER: &str = r#"
struct U { a: vec4<f32>, b: vec4<f32> };
// a = (width, height, vertex count, feather in pixels), b = (invert, opacity, has input, 0)
@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var input: texture_2d<f32>;
@group(0) @binding(2) var<storage, read> pts: array<vec2<f32>>;
@group(0) @binding(3) var output: texture_storage_2d<FORMAT, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let dim = u.a.xy;
    if (f32(id.x) >= dim.x || f32(id.y) >= dim.y) {
        return;
    }
    let p = vec2<f32>(id.xy) + vec2<f32>(0.5);
    let n = u32(u.a.z);
    var cover = 0.0;
    if (n >= 3u) {
        var best = 1.0e20;
        var inside = false;
        var prev = pts[n - 1u] * dim;
        for (var i = 0u; i < n; i = i + 1u) {
            let a = prev;
            let b = pts[i] * dim;
            prev = b;
            let ab = b - a;
            let len2 = dot(ab, ab);
            var t = 0.0;
            if (len2 > 0.0) {
                t = clamp(dot(p - a, ab) / len2, 0.0, 1.0);
            }
            best = min(best, distance(p, a + ab * t));
            // Even-odd rule: toggle at each crossing of the horizontal ray going right.
            if ((a.y > p.y) != (b.y > p.y)) {
                if (p.x < a.x + (p.y - a.y) * ab.x / ab.y) {
                    inside = !inside;
                }
            }
        }
        var d = -best;
        if (inside) {
            d = best;
        }
        let w = max(2.0 * u.a.w, 1.0);
        cover = clamp(0.5 + d / w, 0.0, 1.0);
        if (u.a.w > 0.0) {
            cover = cover * cover * (3.0 - 2.0 * cover);
        }
    }
    if (u.b.x > 0.5) {
        cover = 1.0 - cover;
    }
    cover = cover * u.b.y;
    var color = vec4<f32>(1.0, 1.0, 1.0, cover);
    if (u.b.z > 0.5) {
        let size = vec2<f32>(textureDimensions(input));
        let c = min(vec2<u32>(p / dim * size), textureDimensions(input) - vec2<u32>(1u));
        let e = textureLoad(input, vec2<i32>(c), 0);
        color = vec4<f32>(e.rgb, e.a * cover);
    }
    textureStore(output, vec2<i32>(id.xy), color);
}
"#;

#[derive(Default)]
struct MaskShape {
    /// Control points and smoothing the GPU buffer was written for.
    written: Option<(Vec<[f32; 2]>, u32)>,
    vertices: u32,
    buffer: Option<wgpu::Buffer>,
}

impl Operator for MaskShape {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let (format_name, format) = match ctx.output_format() {
            wgpu::TextureFormat::Rgba8Unorm => ("rgba8unorm", wgpu::TextureFormat::Rgba8Unorm),
            _ => ("rgba16float", wgpu::TextureFormat::Rgba16Float),
        };
        let pipeline = ctx.compute_pipeline(
            &format!("texture.mask_shape.{format_name}"),
            "main",
            &[
                BindingKind::Uniform,
                BindingKind::Texture,
                BindingKind::Storage { read_only: true },
                BindingKind::StorageTexture(format),
            ],
            || SHADER.replace("FORMAT", format_name),
        )?;
        let device = ctx.device;
        let buffer = self.buffer.get_or_insert_with(|| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("projekt.mask_shape.points"),
                size: (MAX_SAMPLES * 8) as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        let points = ctx.params.points("points");
        let smooth = ctx.params.float("smooth").clamp(0.0, 1.0);
        let key = (points, smooth.to_bits());
        if self.written.as_ref() != Some(&key) {
            let mut vertices = outline(&key.0, smooth);
            vertices.truncate(MAX_SAMPLES);
            if !vertices.is_empty() {
                ctx.queue.write_buffer(buffer, 0, bytemuck::cast_slice(&vertices));
            }
            self.vertices = vertices.len() as u32;
            self.written = Some(key);
        }
        let linked = ctx.texture("input").is_some();
        let input = ctx.view_or_empty("input");
        let feather_px = ctx.params.float("feather").clamp(0.0, 0.25) * output.height as f32;
        let uniforms: [f32; 8] = [
            output.width as f32,
            output.height as f32,
            self.vertices as f32,
            feather_px,
            if ctx.params.bool("invert") { 1.0 } else { 0.0 },
            ctx.params.float("opacity").clamp(0.0, 1.0),
            if linked { 1.0 } else { 0.0 },
            0.0,
        ];
        ctx.compute(
            &pipeline,
            &[
                Binding::Uniform(bytemuck::bytes_of(&uniforms)),
                Binding::Texture(&input),
                Binding::Storage(buffer),
                Binding::StorageTexture(&output.view),
            ],
            [output.width.div_ceil(8), output.height.div_ceil(8), 1],
        );
        Ok(OpResult::Image)
    }
}

operator!("texture.mask_shape", MaskShape);

#[cfg(test)]
mod tests {
    use super::outline;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    const SIZE: i32 = 64;

    fn shape(g: &mut History) -> NodeId {
        let n = add_node(g, "texture.mask_shape");
        param(g, n, "tex_resolution", ParamValue::Int(2));
        param(g, n, "tex_width", ParamValue::Int(SIZE));
        param(g, n, "tex_height", ParamValue::Int(SIZE));
        n
    }

    fn alpha(e: &TestEngine, n: NodeId, x: u32, y: u32) -> u8 {
        e.read_rgba8(n).unwrap().get_pixel(x, y).0[3]
    }

    #[test]
    fn default_rectangle_is_opaque_at_center_and_transparent_in_corners() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = shape(&mut g);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(alpha(&e, n, 32, 32), 255);
        assert_eq!(alpha(&e, n, 1, 1), 0);
        assert_eq!(alpha(&e, n, 62, 62), 0);
    }

    #[test]
    fn invert_swaps_inside_and_outside() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = shape(&mut g);
        param(&mut g, n, "invert", ParamValue::Bool(true));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(alpha(&e, n, 32, 32), 0);
        assert_eq!(alpha(&e, n, 1, 1), 255);
    }

    #[test]
    fn feather_makes_a_monotone_gradient() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = shape(&mut g);
        param(&mut g, n, "feather", ParamValue::Float(0.2));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        // Row 32, from the left border to the center: the left edge of the rectangle is x = 16.
        let row: Vec<u8> = (0..=32).map(|x| alpha(&e, n, x, 32)).collect();
        assert!(row.windows(2).all(|w| w[0] <= w[1]), "{row:?}");
        assert!(row[16] > 0 && row[16] < 255, "{row:?}");
        assert!(row.iter().filter(|a| **a > 0 && **a < 255).count() > 4, "{row:?}");
    }

    #[test]
    fn linked_input_is_masked_and_unlinked_gives_the_mask() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let color = add_node(&mut g, "texture.color");
        param(&mut g, color, "color", ParamValue::Color([1.0, 0.0, 0.0, 1.0]));
        let masked = shape(&mut g);
        link(&mut g, color, masked, "input");
        let alone = shape(&mut g);
        e.evaluate(g.graph(), 0.0, &[masked, alone]).unwrap();
        let img = e.read_rgba8(masked).unwrap();
        assert_eq!(img.get_pixel(32, 32).0, [255, 0, 0, 255]);
        assert_eq!(img.get_pixel(1, 1).0[3], 0);
        assert_eq!(e.read_rgba8(alone).unwrap().get_pixel(32, 32).0, [255, 255, 255, 255]);
    }

    #[test]
    fn fewer_than_three_points_gives_an_empty_mask() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let n = shape(&mut g);
        param(&mut g, n, "points", ParamValue::Points(vec![[0.2, 0.2], [0.8, 0.8]]));
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(alpha(&e, n, 32, 32), 0);
    }

    #[test]
    fn smooth_outline_passes_through_the_points() {
        let pts = [[0.25, 0.25], [0.75, 0.25], [0.75, 0.75], [0.25, 0.75]];
        assert_eq!(outline(&pts, 0.0), pts.to_vec());
        let curve = outline(&pts, 1.0);
        assert!(curve.len() > pts.len());
        assert!(pts.iter().all(|p| curve.iter().any(|c| (c[0] - p[0]).abs() < 1e-5 && (c[1] - p[1]).abs() < 1e-5)));
        assert!(outline(&pts[..2], 1.0).is_empty());
    }
}
