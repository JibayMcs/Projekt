//! `geometry.points_to_texture`: the points of a geometry (mesh vertices then Gaussian splats,
//! see [`crate::points`]) written into two data textures, one texel per point, row by row from
//! the top left.
//!
//! - `output`: position in `rgb` (local space of the mesh, instances ignored), `a` = 1 for a
//!   texel that holds a point and 0 for a free one;
//! - `colors`: linear RGBA color (for a splat, the alpha is its opacity), 0 for a free texel;
//! - `channels`: `count`, `written`, `dropped`, `width`, `height` and the bounding box.
//!
//! Both textures are 16-bit floats, the only float format of the engine (every pass samples its
//! inputs with filtering, which 32-bit floats do not allow everywhere). Raw positions therefore
//! keep about 3 significant digits (a step of 1 between 1024 and 2048, finite up to 65504). The
//! normalized mode maps the bounding box to `[0, 1]` (a flat axis gives 0.5), with a step of
//! 1/2048 of the box or better; the box channels give the way back.
//!
//! The node texture (preview, `output.screen`) shows the position data without filtering.

use std::rc::Rc;

use crate::geometry::{Geometry, Mesh};
use crate::operators::channels_to_texture::half_bits;
use crate::splats::SplatCloud;
use crate::{Context, NodeTexture, OpResult, Operator, header, operator, points};
use projekt_graph::TextureFormat;

/// Largest side of an automatic data texture.
const MAX_SIDE: u32 = 8192;
/// Largest finite 16-bit float.
const HALF_MAX: f32 = 65504.0;

const PREVIEW: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(data));
    return textureLoad(data, min(vec2<i32>(in.uv * vec2<f32>(size)), size - 1), 0);
}
"#;

/// Width and height of the smallest near-square texture holding `n` points.
fn auto_size(n: usize) -> [u32; 2] {
    let n = n.max(1) as u64;
    let width = (n.isqrt() + u64::from(n.isqrt().pow(2) < n)).min(u64::from(MAX_SIDE));
    let height = n.div_ceil(width).min(u64::from(MAX_SIDE));
    [width as u32, height as u32]
}

/// Bounding box of the finite coordinates (zero without any).
fn bounds(positions: &[[f32; 3]]) -> ([f32; 3], [f32; 3]) {
    let mut lo = [f32::INFINITY; 3];
    let mut hi = [f32::NEG_INFINITY; 3];
    for p in positions {
        for k in 0..3 {
            if p[k].is_finite() {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    for k in 0..3 {
        if lo[k] > hi[k] {
            (lo[k], hi[k]) = (0.0, 0.0);
        }
    }
    (lo, hi)
}

fn texel(c: [f32; 4]) -> [u8; 8] {
    let mut out = [0u8; 8];
    for (dst, v) in out.as_chunks_mut::<2>().0.iter_mut().zip(c) {
        let v = if v.is_finite() { v.clamp(-HALF_MAX, HALF_MAX) } else { 0.0 };
        *dst = half_bits(v).to_le_bytes();
    }
    out
}

/// The `Rgba16Float` bytes of a texture of `len` texels: the values, then free texels.
fn pack(len: usize, values: &[[f32; 4]]) -> Vec<u8> {
    let mut out: Vec<u8> = points::parallel_map(&values[..values.len().min(len)], |_, &v| texel(v)).into_flattened();
    out.resize(len * 8, 0);
    out
}

/// What the textures were written from: the points (not the material nor the instances) and the
/// settings.
struct Written {
    geometry: Rc<Geometry>,
    normalized: bool,
    auto: bool,
    node_texture: (u32, u32, TextureFormat),
}

impl Written {
    fn same_points(&self, g: &Geometry) -> bool {
        let w = &*self.geometry;
        let same_splats = match (&w.splats, &g.splats) {
            (Some(a), Some(b)) => Rc::<SplatCloud>::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        let same_deformers = Rc::ptr_eq(&w.deformers, &g.deformers) || (w.deformers.is_empty() && g.deformers.is_empty());
        Rc::<Mesh>::ptr_eq(&w.mesh, &g.mesh) && same_splats && same_deformers
    }
}

#[derive(Default)]
struct PointsToTexture {
    written: Option<Written>,
    /// Positions and colors, of the same size.
    data: Option<[NodeTexture; 2]>,
    count: usize,
    dropped: usize,
    channels: Vec<(String, f32)>,
}

/// A data texture: written from the CPU, read by the shaders.
fn data_texture(device: &wgpu::Device, [width, height]: [u32; 2], label: &str) -> NodeTexture {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    NodeTexture { texture, view, width, height, format: TextureFormat::Rgba16Float }
}

impl PointsToTexture {
    fn upload(&mut self, ctx: &Context<'_>, g: &Geometry, size: Option<[u32; 2]>, normalized: bool) {
        let mut positions = points::positions(g);
        let colors = points::colors(g);
        let count = positions.len();
        let size = size.unwrap_or_else(|| auto_size(count));
        let len = size[0] as usize * size[1] as usize;
        let (lo, hi) = bounds(&positions);
        positions.truncate(len);
        let positions = points::parallel_map(&positions, |_, p| {
            let p: [f32; 3] = std::array::from_fn(|k| match normalized {
                false => p[k],
                true if hi[k] > lo[k] => (p[k] - lo[k]) / (hi[k] - lo[k]),
                true => 0.5,
            });
            [p[0], p[1], p[2], 1.0]
        });

        if self.data.as_ref().is_none_or(|[t, _]| [t.width, t.height] != size) {
            self.data = Some([
                data_texture(ctx.device, size, "projekt.point_positions"),
                data_texture(ctx.device, size, "projekt.point_colors"),
            ]);
        }
        let [a, b] = self.data.as_ref().expect("just created");
        for (t, values) in [(a, &positions), (b, &colors)] {
            ctx.queue.write_texture(
                t.texture.as_image_copy(),
                &pack(len, values),
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size[0] * 8), rows_per_image: Some(size[1]) },
                wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
            );
        }

        self.count = count;
        self.dropped = count.saturating_sub(len);
        let values = [
            ("count", count as f32),
            ("written", (count - self.dropped) as f32),
            ("dropped", self.dropped as f32),
            ("width", size[0] as f32),
            ("height", size[1] as f32),
            ("min_x", lo[0]),
            ("min_y", lo[1]),
            ("min_z", lo[2]),
            ("max_x", hi[0]),
            ("max_y", hi[1]),
            ("max_z", hi[2]),
        ];
        self.channels = values.into_iter().map(|(n, v)| (n.to_string(), v)).collect();
    }
}

impl Operator for PointsToTexture {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let Some(input) = ctx.geometry_deferred("input").cloned() else {
            return Err(projekt_i18n::t!("engine.geometry.input_without_geometry"));
        };
        // The points of GPU particles are never read back.
        if input.particles.is_some() {
            self.written = None;
            return Err(projekt_i18n::t!("engine.particles3d.unsupported", port = "input"));
        }
        let auto = ctx.params.bool("auto_size");
        let normalized = ctx.params.int("positions") == 1;
        let node_texture = (output.width, output.height, output.format);
        let unchanged = self.written.as_ref().is_some_and(|w| {
            w.same_points(&input) && w.auto == auto && w.normalized == normalized && w.node_texture == node_texture
        });
        if unchanged {
            return Ok(OpResult::Unchanged);
        }
        // Pending deformers are applied here.
        let baked = input.baked_ref();
        self.upload(ctx, baked, (!auto).then_some([output.width, output.height]), normalized);
        let pipeline =
            ctx.pipeline("geometry.points_to_texture", &["data"], || format!("{}{}", header(&["data"]), PREVIEW))?;
        let view = self.data.as_ref().expect("uploaded")[0].view.clone();
        ctx.draw(&pipeline, &output.view, &Default::default(), &[&view]);
        self.written = Some(Written { geometry: input, normalized, auto, node_texture });
        Ok(OpResult::ChannelsAndImage(self.channels.clone()))
    }

    fn info(&self) -> Option<String> {
        let [t, _] = self.data.as_ref()?;
        Some(projekt_i18n::t!("engine.geometry.points_to_texture.info", points = self.count, width = t.width, height = t.height))
    }

    fn warning(&self) -> Option<String> {
        (self.dropped > 0).then(|| projekt_i18n::t!("engine.geometry.points_to_texture.overflow", dropped = self.dropped))
    }

    fn secondary_textures(&self) -> Vec<(String, NodeTexture)> {
        let Some([positions, colors]) = &self.data else { return Vec::new() };
        vec![("output".to_string(), positions.clone()), ("colors".to_string(), colors.clone())]
    }
}

operator!("geometry.points_to_texture", PointsToTexture);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Engine;
    use crate::geometry::{MAX_VERTICES, cube};
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    /// Texels of a data output, row by row.
    fn read(e: &Engine, node: NodeId, port: &str) -> (u32, u32, Vec<[f32; 4]>) {
        let t = e.port_texture(node, port).expect("data texture");
        let row = (t.width * 8).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = e.device().create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * t.height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = e.device().create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            t.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(t.height) },
            },
            wgpu::Extent3d { width: t.width, height: t.height, depth_or_array_layers: 1 },
        );
        e.queue().submit(Some(encoder.finish()));
        buffer.slice(..).map_async(wgpu::MapMode::Read, |r| r.expect("mapped"));
        e.device().poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = buffer.slice(..).get_mapped_range().unwrap();
        let mut out = Vec::new();
        for y in 0..t.height {
            let line = &data[(y * row) as usize..][..(t.width * 8) as usize];
            for c in line.as_chunks::<8>().0 {
                out.push(std::array::from_fn(|k| crate::f16_to_f32(u16::from_le_bytes([c[2 * k], c[2 * k + 1]]))));
            }
        }
        (t.width, t.height, out)
    }

    fn close(a: &[f32], b: &[f32]) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 2e-3)
    }

    fn channel(e: &Engine, node: NodeId, name: &str) -> f32 {
        e.channels(node).iter().find(|(n, _)| n == name).expect(name).1
    }

    #[test]
    fn sizes_bounds_and_packing() {
        assert_eq!(auto_size(0), [1, 1]);
        assert_eq!(auto_size(1), [1, 1]);
        assert_eq!(auto_size(24), [5, 5]);
        assert_eq!(auto_size(26), [6, 5]);
        assert_eq!(auto_size(MAX_VERTICES), [2829, 2828]);
        assert_eq!(bounds(&[[1.0, f32::NAN, 2.0], [-1.0, f32::NAN, 2.0]]), ([-1.0, 0.0, 2.0], [1.0, 0.0, 2.0]));
        let bytes = pack(2, &[[1.0, f32::NAN, 1e9, 0.0]; 3]);
        assert_eq!(bytes.len(), 16);
        assert_eq!(&bytes[..6], [0x00, 0x3c, 0, 0, 0xff, 0x7b]);
    }

    #[test]
    fn positions_and_colors_come_back_from_the_textures() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "geometry.cube");
        let color = add_node(&mut g, "geometry.points_color");
        let n = add_node(&mut g, "geometry.points_to_texture");
        link(&mut g, c, color, "input");
        link(&mut g, color, n, "input");
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        assert_eq!(e.error(n), None);
        assert_eq!(e.warning(n), None);
        let geometry = e.geometry(color).unwrap().baked();
        let (positions, colors) = (points::positions(&geometry), points::colors(&geometry));
        assert_eq!(channel(&e, n, "count"), positions.len() as f32);
        assert_eq!(channel(&e, n, "dropped"), 0.0);
        for (port, expected) in [
            ("output", positions.iter().map(|p| [p[0], p[1], p[2], 1.0]).collect::<Vec<_>>()),
            ("colors", colors),
        ] {
            let (w, h, texels) = read(&e, n, port);
            assert_eq!([w, h], auto_size(expected.len()));
            for (i, t) in texels.iter().enumerate() {
                let want = expected.get(i).copied().unwrap_or([0.0; 4]);
                assert!(close(t, &want), "{port} {i}: {t:?} instead of {want:?}");
            }
        }
        // Normalized: the box of the cube covers [0, 1].
        int(&mut g, n, "positions", 1);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let (lo, hi) = bounds(&positions);
        assert_eq!(channel(&e, n, "min_x"), lo[0]);
        let (.., texels) = read(&e, n, "output");
        for (p, t) in positions.iter().zip(&texels) {
            let want: [f32; 3] = std::array::from_fn(|k| (p[k] - lo[k]) / (hi[k] - lo[k]));
            assert!(close(&t[..3], &want), "{t:?} instead of {want:?}");
        }
    }

    #[test]
    fn a_fixed_size_reports_the_overflow() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let c = add_node(&mut g, "geometry.cube");
        let n = add_node(&mut g, "geometry.points_to_texture");
        link(&mut g, c, n, "input");
        param(&mut g, n, "auto_size", ParamValue::Bool(false));
        int(&mut g, n, "tex_width", 4);
        int(&mut g, n, "tex_height", 2);
        e.evaluate(g.graph(), 0.0, &[n]).unwrap();
        let count = points::count(e.geometry(c).unwrap());
        assert!(e.warning(n).unwrap().contains(&(count - 8).to_string()));
        assert_eq!(channel(&e, n, "written"), 8.0);
        assert_eq!(channel(&e, n, "dropped"), (count - 8) as f32);
        let (w, h, texels) = read(&e, n, "output");
        assert_eq!((w, h), (4, 2));
        let first = points::positions(e.geometry(c).unwrap());
        for (t, p) in texels.iter().zip(&first) {
            assert!(close(&t[..3], p) && t[3] == 1.0);
        }
    }

    #[test]
    fn splats_follow_the_vertices_and_only_a_point_change_rewrites() {
        let mut splats = SplatCloud::new(0);
        splats.push([4.0, 5.0, 6.0], [0.1; 3], [1.0, 0.0, 0.0, 0.0], 0.5, [0.0; 3], &[]);
        let mesh = Rc::new(cube([1.0; 3], 1));
        let splats = Rc::new(splats);
        let build = || Geometry::with_instances(mesh.clone(), [crate::geometry::Instance::identity()]).with_splats(Some(splats.clone()));
        let g = build();
        assert_eq!(points::positions(&g).last(), Some(&[4.0, 5.0, 6.0]));
        assert_eq!(points::colors(&g).last().unwrap()[3], 0.5);
        let written = Written {
            geometry: Rc::new(build()),
            normalized: false,
            auto: true,
            node_texture: (256, 256, TextureFormat::Rgba16Float),
        };
        assert!(written.same_points(&g.restyled_material(None)));
        assert!(!written.same_points(&g.with_splats(None)));
        assert!(!written.same_points(&Geometry::from_mesh(cube([1.0; 3], 1))));
    }
}
