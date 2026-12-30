//! `geometry.depth_points`: point cloud of a depth texture (`texture.depth_camera`, or the
//! `depth` output of Render 3D).
//!
//! A first pass keeps one texel out of `step` in a small image (depth above, color below), so
//! that only that grid is read back from the GPU, without ever waiting (the cloud is one or two
//! frames late). The step grows until the grid holds at most `max_points`: the cost is bounded
//! whatever the size of the input.
//!
//! The optics come from the parameters, or from the `optics` channels of the depth camera.
//! Points are in meters, y up, the camera looking toward -z from `z = pivot`; their normal is
//! zero (unlit, like other point clouds).

use std::rc::Rc;

use super::geometry_common::{GeometryNode, Producer};
use crate::geometry::{Geometry, Mesh, Vertex};
use crate::share::pixels::{Frame, PixelLayout};
use crate::share::readback::Readback;
use crate::{Context, FullscreenPipeline, NodeTexture, Params, Uniforms, header, operator};

/// u.p = (step, inverted, has color, grid height)
const SAMPLE: &str = r#"
@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    var g = vec2<i32>(in.pos.xy);
    let rows = i32(u.p.w);
    let lower = g.y >= rows;
    if (lower) {
        g.y -= rows;
    }
    let size = vec2<i32>(textureDimensions(depth));
    let step = i32(u.p.x);
    let at = min(g * step + vec2<i32>(step / 2), size - 1);
    if (lower) {
        if (u.p.z < 0.5) {
            return vec4<f32>(1.0);
        }
        let uv = (vec2<f32>(at) + 0.5) / vec2<f32>(size);
        return vec4<f32>(textureSampleLevel(color, smp, uv, 0.0).rgb, 1.0);
    }
    let t = textureLoad(depth, at, 0);
    var d = t.r;
    if (u.p.y > 0.5) {
        d = 1.0 - d;
    }
    let valid = t.a >= 0.5 && d > 0.0 && d < 0.9999;
    let v = u32(round(clamp(d, 0.0, 1.0) * 65535.0));
    return vec4<f32>(f32(v >> 8u) / 255.0, f32(v & 255u) / 255.0, 0.0, select(0.0, 1.0, valid));
}
"#;

/// Grid sampled in a `width` x `height` input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Grid {
    width: u32,
    height: u32,
    step: u32,
}

impl Grid {
    /// The asked step, or the first larger one that gives at most `max_points` points and a
    /// sampling image (twice the grid height) within `max_side`.
    fn new(width: u32, height: u32, step: u32, max_points: u32, max_side: u32) -> Self {
        let mut grid = Grid { width, height, step: step.max(1) };
        while u64::from(grid.columns()) * u64::from(grid.rows()) > u64::from(max_points.max(1))
            || grid.columns() > max_side
            || grid.rows() > max_side / 2
        {
            grid.step += 1;
        }
        grid
    }

    fn columns(&self) -> u32 {
        self.width.div_ceil(self.step)
    }

    fn rows(&self) -> u32 {
        self.height.div_ceil(self.step)
    }

    /// Input pixel sampled by the grid cell `(i, j)` (same rule as the shader).
    fn pixel(&self, i: u32, j: u32) -> (u32, u32) {
        let at = |g: u32, size: u32| (g * self.step + self.step / 2).min(size - 1);
        (at(i, self.width), at(j, self.height))
    }
}

/// What turns a depth texel into a point.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Optics {
    near: f32,
    far: f32,
    inverted: bool,
    /// Tangents of the half fields of view of the image.
    tan: [f32; 2],
    /// Optical axis, in image coordinates.
    center: [f32; 2],
}

impl Optics {
    fn read(ctx: &Context<'_>) -> Self {
        let channel = |name| ctx.channel("optics", name).filter(|v| v.is_finite());
        let p = ctx.params;
        let near = channel("near").unwrap_or_else(|| p.float("near")).max(0.0);
        let far = channel("far").unwrap_or_else(|| p.float("far")).max(near + 0.01);
        let inverted = channel("inverted").map_or_else(|| p.bool("invert"), |v| v > 0.5);
        let tan_half = |degrees: f32| (degrees.clamp(1.0, 170.0).to_radians() * 0.5).tan();
        let aspect = ctx.texture("depth").map_or(1.0, |t| t.width as f32 / t.height.max(1) as f32);
        // A camera without a frame yet publishes a zero field of view.
        let tan_y = tan_half(channel("fov_y").filter(|v| *v > 0.0).unwrap_or_else(|| p.float("fov")));
        let tan_x = channel("fov_x").filter(|v| *v > 0.0).map_or(tan_y * aspect, tan_half);
        let center = [channel("center_x").unwrap_or(0.5), channel("center_y").unwrap_or(0.5)];
        Self { near, far, inverted, tan: [tan_x, tan_y], center }
    }
}

/// Points of the sampling image: camera space turned to y up, z toward the viewer.
fn points(image: &Frame, grid: Grid, o: &Optics, threshold: f32, pivot: f32) -> Geometry {
    let (columns, rows) = (grid.columns() as usize, grid.rows() as usize);
    let mut vertices = Vec::new();
    let mut colors = Vec::new();
    if image.data.len() >= columns * rows * 8 {
        for j in 0..rows {
            for i in 0..columns {
                let at = (j * columns + i) * 4;
                let t = &image.data[at..at + 4];
                if t[3] < 128 {
                    continue;
                }
                let d = f32::from(u16::from_be_bytes([t[0], t[1]])) / 65535.0;
                let z = o.near + d * (o.far - o.near);
                if threshold > 0.0 && z > threshold {
                    continue;
                }
                let (px, py) = grid.pixel(i as u32, j as u32);
                let uv = [(px as f32 + 0.5) / grid.width as f32, (py as f32 + 0.5) / grid.height as f32];
                let x = (uv[0] - o.center[0]) * 2.0 * o.tan[0] * z;
                let y = (uv[1] - o.center[1]) * 2.0 * o.tan[1] * z;
                vertices.push(Vertex { position: [x, -y, pivot - z], uv, ..Default::default() });
                let c = &image.data[at + columns * rows * 4..];
                colors.push([c[0], c[1], c[2], 255].map(|v| f32::from(v) / 255.0));
            }
        }
    }
    Geometry::from_mesh(Mesh::points(vertices, Some(colors)))
}

#[derive(Default)]
struct DepthPoints {
    pipeline: Option<Rc<FullscreenPipeline>>,
    target: Option<NodeTexture>,
    readback: Readback,
    grid: Option<Grid>,
    /// Last sampling image read back.
    image: Option<Frame>,
    revision: u64,
}

impl Producer for DepthPoints {
    fn update(&mut self, ctx: &mut Context<'_>) -> Result<(), String> {
        let Some(depth) = ctx.texture("depth").cloned() else {
            self.readback = Readback::default();
            self.grid = None;
            self.image = None;
            return Ok(());
        };
        let max_side = ctx.device.limits().max_texture_dimension_2d;
        let grid = Grid::new(
            depth.width,
            depth.height,
            ctx.params.int("step").clamp(1, 64) as u32,
            ctx.params.int("max_points").clamp(1000, 500_000) as u32,
            max_side,
        );
        if self.grid != Some(grid) {
            // Copies in flight belong to the previous grid.
            self.readback = Readback::default();
            self.image = None;
            self.grid = Some(grid);
            self.revision += 1;
        }
        let mut frame = self.readback.collect(ctx.device);
        if ctx.offline() {
            // Export: always exactly one frame late.
            let _ = ctx.device.poll(wgpu::PollType::wait_indefinitely());
            frame = self.readback.collect(ctx.device).or(frame);
        }
        if let Some(frame) = frame
            && self.image.as_ref() != Some(&frame)
        {
            self.image = Some(frame);
            self.revision += 1;
        }
        let size = (grid.columns(), grid.rows() * 2);
        if self.target.as_ref().is_none_or(|t| (t.width, t.height) != size) {
            self.target = Some(crate::create_texture(ctx.device, size.0, size.1, projekt_graph::TextureFormat::Rgba8, "projekt.depth_points"));
        }
        if self.pipeline.is_none() {
            let source = format!("{}{SAMPLE}", header(&["depth", "color"]));
            let p = FullscreenPipeline::compile(ctx.device, "geometry.depth_points", &source, 2, wgpu::TextureFormat::Rgba8Unorm)?;
            self.pipeline = Some(Rc::new(p));
        }
        let pipeline = self.pipeline.clone().expect("compiled");
        let target = self.target.as_ref().expect("sampling image").view.clone();
        let has_color = ctx.texture("color").is_some();
        let color = ctx.view_or_empty("color");
        let inverted = Optics::read(ctx).inverted;
        let u = Uniforms::p([grid.step as f32, f32::from(u8::from(inverted)), f32::from(u8::from(has_color)), grid.rows() as f32]);
        ctx.draw(&pipeline, &target, &u, &[&depth.view, &color]);
        self.readback.encode(ctx, &target, size, PixelLayout::Rgba)?;
        Ok(())
    }

    fn produce(&mut self, ctx: &Context<'_>) -> Result<Geometry, String> {
        let (Some(grid), Some(_)) = (self.grid, ctx.texture("depth")) else {
            return Err(projekt_i18n::t!("engine.texture.depth_input_unlinked"));
        };
        let empty = Frame { width: 0, height: 0, layout: PixelLayout::Rgba, opaque: false, data: Vec::new() };
        let threshold = ctx.params.float("threshold");
        Ok(points(self.image.as_ref().unwrap_or(&empty), grid, &Optics::read(ctx), threshold, ctx.params.float("pivot")))
    }

    fn key(&self, ctx: &Context<'_>) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let o = Optics::read(ctx);
        let mut h = DefaultHasher::new();
        (self.revision, o.inverted, ctx.texture("depth").is_some()).hash(&mut h);
        [o.near, o.far, o.tan[0], o.tan[1], o.center[0], o.center[1]].map(f32::to_bits).hash(&mut h);
        h.finish()
    }

    /// The readback arrives frames after it is asked, and the depth can change at any time.
    fn time_dependent(&self, _params: &Params<'_>) -> bool {
        true
    }
}

operator!("geometry.depth_points", GeometryNode<DepthPoints>);

#[cfg(test)]
mod tests {
    use projekt_graph::{Command, Graph, History, ParamValue};

    use super::*;
    use crate::depth_source::Intrinsics;
    use crate::tests::*;

    #[test]
    fn the_grid_stays_within_the_budget() {
        let g = Grid::new(4096, 4096, 1, 100_000, 8192);
        assert!(g.columns() * g.rows() <= 100_000 && g.step == 13, "{g:?}");
        assert_eq!(Grid::new(320, 240, 2, 100_000, 8192).step, 2);
        assert_eq!(Grid::new(5, 5, 4, 10, 8192).pixel(1, 1), (4, 4));
    }

    #[test]
    fn points_are_deprojected_like_the_camera() {
        let k = Intrinsics::from_horizontal_fov(4, 2, 90.0);
        let grid = Grid::new(4, 2, 1, 1000, 8192);
        let optics = Optics { near: 1.0, far: 3.0, inverted: false, tan: [2.0 / k.fx, 1.0 / k.fy], center: [0.5, 0.5] };
        let mut data = vec![0u8; 4 * 2 * 8];
        // Cell (3, 1) at the middle of the range, cell (0, 0) invalid, colors red.
        data[7 * 4..8 * 4].copy_from_slice(&[0x80, 0, 0, 255]);
        data[8 * 4 + 7 * 4..8 * 4 + 8 * 4].copy_from_slice(&[255, 0, 0, 255]);
        let image = Frame { width: 4, height: 4, layout: PixelLayout::Rgba, opaque: false, data };
        let g = points(&image, grid, &optics, 0.0, 2.0);
        assert_eq!(g.mesh.vertices.len(), 1);
        let z = 1.0 + 2.0 * (32768.0 / 65535.0);
        let [x, y, depth] = k.deproject(3.5, 1.5, z);
        let got = g.mesh.vertices[0].position;
        assert!(got.iter().zip([x, -y, 2.0 - depth]).all(|(a, b)| (a - b).abs() < 1e-5), "{got:?}");
        assert_eq!(g.mesh.color(0), [1.0, 0.0, 0.0, 1.0]);
        assert!(points(&image, grid, &optics, 1.5, 2.0).mesh.vertices.is_empty());
    }

    #[test]
    fn the_camera_gives_a_colored_cloud_for_the_point_nodes() {
        let Some(mut e) = engine() else { return };
        e.set_offline(true);
        let mut g = History::new(Graph::new());
        let camera = add_node(&mut g, "texture.depth_camera");
        let cloud = add_node(&mut g, "geometry.depth_points");
        let decimate = add_node(&mut g, "geometry.points_decimate");
        link(&mut g, camera, cloud, "depth");
        for (from, to) in [("color", "color"), ("channels", "optics")] {
            g.apply(Command::Connect { from: (camera, from.into()), to: (cloud, to.into()) }).unwrap();
        }
        link(&mut g, cloud, decimate, "input");
        param(&mut g, cloud, "step", ParamValue::Int(4));
        for i in 0..4 {
            e.evaluate(g.graph(), i as f32 / 30.0, &[decimate]).unwrap();
        }
        assert_eq!(e.error(cloud), None);
        assert_eq!(e.error(decimate), None);
        let geometry = e.geometry(cloud).expect("cloud");
        let n = geometry.mesh.vertices.len();
        assert!(geometry.mesh.is_point_cloud() && n > 3000 && n <= 80 * 60, "{n} points");
        // Every point lies on the simulated scene: not behind the wall, not below the floor.
        for v in &geometry.mesh.vertices {
            let [_, y, z] = v.position;
            assert!(2.0 - z <= 3.51 && y >= -1.11, "{:?}", v.position);
        }
    }
}
