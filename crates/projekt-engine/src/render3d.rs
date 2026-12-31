//! 3D rendering: pipelines with a depth buffer, vertex and instance buffers,
//! point, line and triangle topologies, and a perspective [`Camera`] (view and
//! projection matrices, orbit, field of view).
//!
//! The WGSL shader defines `vs` and `fs`; its resources are in group 0 (see
//! [`crate::bindings`]), visible from both stages. Vertices come in through the
//! `@location(n)` of the [`VertexLayout`]s, numbered in attribute order.

use crate::gpu_state::DEPTH_FORMAT;
use crate::bindings::{Binding, BindingKind, bind_group_layout, bind_group};
use crate::fullscreen::clean_error;
use crate::fullscreen::shader_guard::{self, Guard};
use crate::pass_cache::SlotList;

/// 4x4 column-major matrix (`m[column][row]`), like `mat4x4<f32>` in WGSL: `bytemuck`
/// copies it as is into a uniform buffer.
pub type Mat4 = [[f32; 4]; 4];

pub fn identity() -> Mat4 {
    [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]
}

/// Product `a * b` (b applied first).
pub fn multiply(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut r = [[0.0; 4]; 4];
    for (c, col) in r.iter_mut().enumerate() {
        for (row, v) in col.iter_mut().enumerate() {
            *v = (0..4).map(|k| a[k][row] * b[c][k]).sum();
        }
    }
    r
}

fn subtract(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross_product(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot_product(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let n = dot_product(v, v).sqrt().max(1e-12);
    [v[0] / n, v[1] / n, v[2] / n]
}

/// View matrix of an eye at `eye` looking at `target` (world to eye, right-handed, the eye
/// looks towards -Z).
pub fn look_at(eye: [f32; 3], target: [f32; 3], up: [f32; 3]) -> Mat4 {
    let f = normalize(subtract(target, eye));
    let s = normalize(cross_product(f, up));
    let u = cross_product(s, f);
    [
        [s[0], u[0], -f[0], 0.0],
        [s[1], u[1], -f[1], 0.0],
        [s[2], u[2], -f[2], 0.0],
        [-dot_product(s, eye), -dot_product(u, eye), dot_product(f, eye), 1.0],
    ]
}

/// Orthographic projection of a box `2 * half_width` by `2 * half_height` (eye to clip, depth 0 at
/// `near` and 1 at `far` in front of the eye, like wgpu).
pub fn orthographic(half_width: f32, half_height: f32, near: f32, far: f32) -> Mat4 {
    [
        [1.0 / half_width, 0.0, 0.0, 0.0],
        [0.0, 1.0 / half_height, 0.0, 0.0],
        [0.0, 0.0, 1.0 / (near - far), 0.0],
        [0.0, 0.0, near / (near - far), 1.0],
    ]
}

/// Perspective camera, right-handed frame (Y up), clip depth from 0 to 1 like wgpu.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub position: [f32; 3],
    pub target: [f32; 3],
    pub up: [f32; 3],
    /// Vertical field of view, in degrees.
    pub field_of_view: f32,
    pub aspect: f32,
    pub near: f32,
    pub far: f32,
    /// Lens shift, in image sizes: the image slides to the right and upwards by this much, so
    /// what is in front of the lens moves to the left and downwards. Zero: symmetrical.
    pub shift: [f32; 2],
}

impl Camera {
    /// Camera orbiting around `center`: `azimuth` (around Y) and `elevation` in
    /// degrees, `distance` from the center. Azimuth 0, elevation 0: on the +Z axis, looking toward -Z.
    pub fn orbit(center: [f32; 3], distance: f32, azimuth: f32, elevation: f32, field_of_view: f32, aspect: f32) -> Self {
        let (az, el) = (azimuth.to_radians(), elevation.clamp(-89.0, 89.0).to_radians());
        let position = [
            center[0] + distance * el.cos() * az.sin(),
            center[1] + distance * el.sin(),
            center[2] + distance * el.cos() * az.cos(),
        ];
        Self { position, target: center, up: [0.0, 1.0, 0.0], field_of_view, aspect, near: 0.05, far: 100.0, shift: [0.0; 2] }
    }

    /// Like [`Camera::orbit`] without its limit on the elevation, up to straight above or below:
    /// `up` comes from the angles, so the azimuth still turns the image there.
    pub fn orbit_exact(center: [f32; 3], distance: f32, azimuth: f32, elevation: f32, field_of_view: f32, aspect: f32) -> Self {
        let ((sa, ca), (se, ce)) = (f64::from(azimuth).to_radians().sin_cos(), f64::from(elevation).to_radians().sin_cos());
        let back = [ce * sa, se, ce * ca];
        Self {
            position: std::array::from_fn(|k| (f64::from(center[k]) + f64::from(distance) * back[k]) as f32),
            up: [-se * sa, ce, -se * ca].map(|v| v as f32),
            ..Self::orbit(center, distance, azimuth, elevation, field_of_view, aspect)
        }
    }

    /// The camera with this lens shift (see [`Camera::shift`]).
    pub fn shifted(self, x: f32, y: f32) -> Self {
        Self { shift: [x, y], ..self }
    }

    /// The camera banked by `degrees` around its view axis: `up` turns towards the right of
    /// the camera, so the image turns counterclockwise. Zero changes nothing.
    pub fn rolled(mut self, degrees: f32) -> Self {
        if degrees == 0.0 {
            return self;
        }
        let forward = normalize(subtract(self.target, self.position));
        let right = normalize(cross_product(forward, self.up));
        let up = cross_product(right, forward);
        let (sin, cos) = degrees.to_radians().sin_cos();
        self.up = std::array::from_fn(|k| up[k] * cos + right[k] * sin);
        self
    }

    /// View matrix (world to camera).
    pub fn view(&self) -> Mat4 {
        look_at(self.position, self.target, self.up)
    }

    /// Perspective projection matrix (camera to clip, z from 0 to 1).
    pub fn projection(&self) -> Mat4 {
        let f = 1.0 / (self.field_of_view.to_radians() / 2.0).tan();
        let (n, far) = (self.near, self.far);
        [
            [f / self.aspect, 0.0, 0.0, 0.0],
            [0.0, f, 0.0, 0.0],
            [2.0 * self.shift[0], 2.0 * self.shift[1], far / (n - far), -1.0],
            [0.0, 0.0, n * far / (n - far), 0.0],
        ]
    }

    /// `projection * view`, to pass to the shader as a uniform.
    pub fn view_projection(&self) -> Mat4 {
        multiply(&self.projection(), &self.view())
    }
}

/// A vertex (or instance) buffer: its step mode, its stride and its attributes.
#[derive(Debug, Clone)]
pub struct VertexLayout {
    /// `Vertex` (one step per vertex) or `Instance` (one step per instance).
    pub step: wgpu::VertexStepMode,
    pub stride: u64,
    /// `(format, offset in bytes)`, the `@location`s continue from one buffer to the next.
    pub attributes: Vec<(wgpu::VertexFormat, u64)>,
}

/// Configuration of a 3D render pipeline.
#[derive(Debug, Clone)]
pub struct Render3dConfig {
    pub format: wgpu::TextureFormat,
    pub topology: wgpu::PrimitiveTopology,
    /// Depth test and write ([`DEPTH_FORMAT`]): the pass must then be given
    /// a depth buffer.
    pub depth: bool,
    pub culling: Option<wgpu::Face>,
    pub layouts: Vec<VertexLayout>,
    pub bindings: Vec<BindingKind>,
    /// Additive blending (color and alpha added to the target) instead of overwriting.
    pub additive: bool,
    /// With `additive`: the alpha is composited over the one of the target instead of being added
    /// to it, so that it stays at most 1.
    pub alpha_over: bool,
    /// Number of samples of the target (1 or 4): the pipeline must match the pass.
    pub samples: u32,
    /// Writing to the depth buffer (false for a background).
    pub depth_write: bool,
    /// Depth comparison (`Less` by default; `Always` disables occlusion).
    pub comparison: wgpu::CompareFunction,
    /// Second color target of the same format (location 1), for example the glow emission.
    pub second_target: bool,
    /// Premultiplied alpha blending (`src + dst * (1 - src.a)`, color and alpha), for
    /// transparent primitives drawn back to front (the Gaussian splats). Ignored if `additive`.
    pub premultiplied: bool,
    /// Fragment stage and color target. Without them the pipeline writes the depth alone (the
    /// shadow maps): `fs` may exist in the module, it is not used.
    pub color: bool,
    /// Length in bytes of the user code at the start of the source: its loops are then bounded
    /// (see `shader_guard.rs`). `None` when the source is entirely the engine's.
    pub user_code: Option<usize>,
}

impl Render3dConfig {
    /// Triangles, depth enabled, no culling and no bindings.
    pub fn new(format: wgpu::TextureFormat) -> Self {
        Self {
            format,
            topology: wgpu::PrimitiveTopology::TriangleList,
            depth: true,
            culling: None,
            layouts: Vec::new(),
            bindings: Vec::new(),
            additive: false,
            alpha_over: false,
            samples: 1,
            depth_write: true,
            comparison: wgpu::CompareFunction::Less,
            second_target: false,
            premultiplied: false,
            color: true,
            user_code: None,
        }
    }
}

/// 3D render pipeline.
pub struct Render3dPipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    types: Vec<BindingKind>,
    depth: bool,
}

/// Where to draw: color and, if the pipeline has depth, depth buffer.
pub struct Target3d<'a> {
    pub color: &'a wgpu::TextureView,
    pub depth: Option<&'a wgpu::TextureView>,
    /// Clear color (linear RGBA); depth is cleared to 1.
    pub background: [f32; 4],
}

/// What is drawn.
pub struct Draw<'a> {
    /// Vertex buffers, in the order of [`Render3dConfig::layouts`].
    pub vertices: &'a [&'a wgpu::Buffer],
    /// u32 index buffer and their count; otherwise `vertex_count` vertices are drawn.
    pub indices: Option<(&'a wgpu::Buffer, u32)>,
    pub vertex_count: u32,
    pub instance_count: u32,
}

impl Render3dPipeline {
    /// Compiles `source` (entry points `vs` and `fs`). The error is a readable message.
    pub fn compile(device: &wgpu::Device, name: &str, source: &str, config: &Render3dConfig) -> Result<Self, String> {
        // No overrun flag here: a fragment that writes a buffer loses the early depth test.
        let guarded = match config.user_code {
            Some(_) => {
                let options = Guard { user_code: config.user_code, ..Default::default() };
                Some(shader_guard::create_module(device, name, source, options)?.module)
            }
            None => None,
        };
        let guard = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let layout = bind_group_layout(device, name, &config.bindings, wgpu::ShaderStages::VERTEX_FRAGMENT);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(name),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = guarded.unwrap_or_else(|| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(name),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        });
        let mut location = 0;
        let attributes: Vec<Vec<wgpu::VertexAttribute>> = config
            .layouts
            .iter()
            .map(|d| {
                d.attributes
                    .iter()
                    .map(|&(format, offset)| {
                        location += 1;
                        wgpu::VertexAttribute { format, offset, shader_location: location - 1 }
                    })
                    .collect()
            })
            .collect();
        let buffers: Vec<Option<wgpu::VertexBufferLayout>> = config
            .layouts
            .iter()
            .zip(&attributes)
            .map(|(d, a)| Some(wgpu::VertexBufferLayout { array_stride: d.stride, step_mode: d.step, attributes: a }))
            .collect();
        let component = |dst_factor| wgpu::BlendComponent { src_factor: wgpu::BlendFactor::One, dst_factor, operation: wgpu::BlendOperation::Add };
        let blend = |dst_factor| wgpu::BlendState { color: component(dst_factor), alpha: component(dst_factor) };
        let target = Some(wgpu::ColorTargetState {
            format: config.format,
            blend: if config.additive && config.alpha_over {
                Some(wgpu::BlendState { color: component(wgpu::BlendFactor::One), alpha: component(wgpu::BlendFactor::OneMinusSrcAlpha) })
            } else if config.additive {
                Some(blend(wgpu::BlendFactor::One))
            } else if config.premultiplied {
                Some(blend(wgpu::BlendFactor::OneMinusSrcAlpha))
            } else {
                None
            },
            write_mask: wgpu::ColorWrites::ALL,
        });
        let targets: Vec<Option<wgpu::ColorTargetState>> =
            if config.second_target { vec![target.clone(), target] } else { vec![target] };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(name),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &buffers,
            },
            primitive: wgpu::PrimitiveState { topology: config.topology, cull_mode: config.culling, ..Default::default() },
            depth_stencil: config.depth.then(|| wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(config.depth_write),
                depth_compare: Some(config.comparison),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState { count: config.samples, ..Default::default() },
            fragment: config.color.then(|| wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &targets,
            }),
            multiview_mask: None,
            cache: None,
        });
        match pollster::block_on(guard.pop()) {
            None => Ok(Self { pipeline, layout, types: config.bindings.clone(), depth: config.depth }),
            Some(e) => Err(clean_error(&e.to_string())),
        }
    }

    /// Encodes a pass that clears the target then draws.
    pub fn draw(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        target: &Target3d<'_>,
        bindings: &[Binding<'_>],
        draw: &Draw<'_>,
    ) {
        let binding = bind_group(device, &self.layout, &self.types, bindings);
        self.record(encoder, target, &binding, draw);
    }

    /// The bind group of a draw, reused from the next slot of `slots`.
    pub(crate) fn bind(&self, slots: &mut SlotList, device: &wgpu::Device, queue: &wgpu::Queue, bindings: &[Binding<'_>]) -> wgpu::BindGroup {
        assert_eq!(self.types.len(), bindings.len(), "number of bindings differs from the pipeline's");
        slots.bind(device, queue, &self.layout, bindings)
    }

    /// Like [`draw`](Self::draw), with a bind group of [`bind`](Self::bind).
    pub(crate) fn record(&self, encoder: &mut wgpu::CommandEncoder, target: &Target3d<'_>, binding: &wgpu::BindGroup, draw: &Draw<'_>) {
        let [r, g, b, a] = target.background.map(f64::from);
        let depth = self.depth.then(|| wgpu::RenderPassDepthStencilAttachment {
            view: target.depth.expect("this pipeline needs a depth buffer"),
            depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
            stencil_ops: None,
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("projekt.pass_3d"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target.color,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: depth,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        self.draw_bound(&mut pass, binding, draw);
    }
}

/// 3D render pass that hosts several draws (a scene: background, then one draw per
/// object), with multisampling and an optional second target.
pub struct ScenePass<'a> {
    /// Color target; multisampled if `resolution` is given.
    pub color: &'a wgpu::TextureView,
    /// Single-sample texture where the multisampled target is resolved.
    pub resolution: Option<&'a wgpu::TextureView>,
    /// Second target (location 1) and its optional resolution.
    pub second: Option<(&'a wgpu::TextureView, Option<&'a wgpu::TextureView>)>,
    pub depth: &'a wgpu::TextureView,
    /// Keeps the depth buffer at the end of the pass (to read it afterwards).
    pub keep_depth: bool,
    /// Clear color of the first target; the second is cleared to transparent.
    pub background: [f32; 4],
}

impl<'a> ScenePass<'a> {
    /// Opens the pass: clears the targets and the depth (to 1).
    pub fn open<'e>(&self, encoder: &'e mut wgpu::CommandEncoder) -> wgpu::RenderPass<'e> {
        let [r, g, b, a] = self.background.map(f64::from);
        let ops = |c: wgpu::Color, resolved: bool| wgpu::Operations {
            load: wgpu::LoadOp::Clear(c),
            // A resolved multisampled target does not need to be kept.
            store: if resolved { wgpu::StoreOp::Discard } else { wgpu::StoreOp::Store },
        };
        let mut targets = vec![Some(wgpu::RenderPassColorAttachment {
            view: self.color,
            depth_slice: None,
            resolve_target: self.resolution,
            ops: ops(wgpu::Color { r, g, b, a }, self.resolution.is_some()),
        })];
        if let Some((view, resolution)) = self.second {
            targets.push(Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: resolution,
                ops: ops(wgpu::Color::TRANSPARENT, resolution.is_some()),
            }));
        }
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("projekt.scene_pass"),
            color_attachments: &targets,
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: self.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: if self.keep_depth { wgpu::StoreOp::Store } else { wgpu::StoreOp::Discard },
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        })
    }
}

impl Render3dPipeline {
    /// Draws into an already open pass (see [`ScenePass::open`]).
    pub fn draw_into(&self, device: &wgpu::Device, pass: &mut wgpu::RenderPass<'_>, bindings: &[Binding<'_>], draw: &Draw<'_>) {
        let binding = bind_group(device, &self.layout, &self.types, bindings);
        self.draw_bound(pass, &binding, draw);
    }

    /// Like [`draw_into`](Self::draw_into), with a bind group of [`bind`](Self::bind).
    pub(crate) fn draw_bound(&self, pass: &mut wgpu::RenderPass<'_>, binding: &wgpu::BindGroup, draw: &Draw<'_>) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, binding, &[]);
        for (i, t) in draw.vertices.iter().enumerate() {
            pass.set_vertex_buffer(i as u32, t.slice(..));
        }
        let instances = 0..draw.instance_count.max(1);
        match draw.indices {
            Some((buffer, n)) => {
                pass.set_index_buffer(buffer.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..n, 0, instances);
            }
            None => pass.draw(0..draw.vertex_count, instances),
        }
    }

    /// Like [`draw_bound`](Self::draw_bound) for an indexed draw of `instances` instances, once
    /// per element of the vertex buffer `slot`, whose layout has a zero stride: every instance
    /// of a draw reads the same element, `size` bytes long.
    pub(crate) fn draw_bound_per_element(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        binding: &wgpu::BindGroup,
        draw: &Draw<'_>,
        (slot, size, elements): (u32, u64, u32),
    ) {
        let Some((indices, n)) = draw.indices else { return };
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, binding, &[]);
        for (i, t) in draw.vertices.iter().enumerate() {
            pass.set_vertex_buffer(i as u32, t.slice(..));
        }
        pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
        for element in 0..u64::from(elements) {
            pass.set_vertex_buffer(slot, draw.vertices[slot as usize].slice(element * size..));
            pass.draw_indexed(0..n, 0, 0..draw.instance_count);
        }
    }

    /// Draws into an already open pass with the arguments of `indirect` (a buffer with
    /// `INDIRECT` usage holding `[vertex_count, instance_count, first_vertex, first_instance]`
    /// as `u32` at `offset`), without vertex buffers.
    pub fn draw_indirect_into(
        &self,
        device: &wgpu::Device,
        pass: &mut wgpu::RenderPass<'_>,
        bindings: &[Binding<'_>],
        indirect: &wgpu::Buffer,
        offset: u64,
    ) {
        let binding = bind_group(device, &self.layout, &self.types, bindings);
        self.draw_indirect_bound(pass, &binding, indirect, offset);
    }

    /// Like [`draw_indirect_into`](Self::draw_indirect_into), with a bind group of
    /// [`bind`](Self::bind).
    pub(crate) fn draw_indirect_bound(&self, pass: &mut wgpu::RenderPass<'_>, binding: &wgpu::BindGroup, indirect: &wgpu::Buffer, offset: u64) {
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, binding, &[]);
        pass.draw_indirect(indirect, offset);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gpu_state::DepthBuffer;
    use crate::tests::engine;
    use wgpu::util::DeviceExt;

    const SHADER: &str = r#"
struct Uniforms { vp: mat4x4<f32> };
@group(0) @binding(0) var<uniform> u: Uniforms;
struct Output { @builtin(position) pos: vec4<f32>, @location(0) color: vec3<f32> };
@vertex
fn vs(@location(0) p: vec3<f32>, @location(1) offset: vec4<f32>, @location(2) color: vec4<f32>) -> Output {
    var o: Output;
    o.pos = u.vp * vec4<f32>(p + offset.xyz, 1.0);
    o.color = color.rgb;
    return o;
}
@fragment
fn fs(in: Output) -> @location(0) vec4<f32> { return vec4<f32>(in.color, 1.0); }
"#;

    #[test]
    fn the_camera_projects_the_center_to_the_middle_of_the_screen() {
        let c = Camera::orbit([0.0; 3], 3.0, 0.0, 0.0, 60.0, 1.0);
        let m = c.view_projection();
        let (x, y, z, w) = (m[3][0], m[3][1], m[3][2], m[3][3]); // image of the origin
        assert!(x.abs() < 1e-5 && y.abs() < 1e-5);
        assert!((0.0..1.0).contains(&(z / w)), "ndc depth {}", z / w);
        // A point closer to the camera (z = +1) has a smaller depth.
        let p = |z: f32| (m[0][2] * 0.0 + m[1][2] * 0.0 + m[2][2] * z + m[3][2]) / (m[2][3] * z + m[3][3]);
        assert!(p(1.0) < p(0.0));
    }

    /// Position of `p` on the image of `c`, in NDC.
    fn ndc(c: &Camera, p: [f32; 3]) -> [f32; 2] {
        let m = c.view_projection();
        let v: [f32; 4] = std::array::from_fn(|r| m[0][r] * p[0] + m[1][r] * p[1] + m[2][r] * p[2] + m[3][r]);
        [v[0] / v[3], v[1] / v[3]]
    }

    #[test]
    fn the_lens_shift_slides_the_image_and_zero_changes_no_bit() {
        let c = Camera::orbit([0.3, 1.0, -2.0], 7.0, 33.0, 12.0, 50.0, 16.0 / 9.0).rolled(9.0);
        let f = 1.0 / (50.0f32.to_radians() / 2.0).tan();
        let straight = [
            [f / (16.0 / 9.0), 0.0, 0.0, 0.0],
            [0.0, f, 0.0, 0.0],
            [0.0, 0.0, c.far / (c.near - c.far), -1.0],
            [0.0, 0.0, c.near * c.far / (c.near - c.far), 0.0],
        ];
        let bits = |m: Mat4| m.map(|column| column.map(f32::to_bits));
        assert_eq!(bits(c.projection()), bits(straight));
        assert_eq!(bits(c.shifted(0.0, 0.0).view_projection()), bits(c.view_projection()));
        for p in [[0.0; 3], [2.0, 3.0, -4.0], [-1.0, 0.5, 1.0]] {
            let (a, b) = (ndc(&c, p), ndc(&c.shifted(0.25, -0.4), p));
            assert!((a[0] - 0.5 - b[0]).abs() < 1e-5 && (a[1] + 0.8 - b[1]).abs() < 1e-5, "{a:?} {b:?}");
        }
    }

    #[test]
    fn the_exact_orbit_goes_up_to_the_vertical() {
        let p = [0.4, -0.3, 0.8];
        for (azimuth, elevation) in [(0.0, 0.0), (120.0, 60.0), (-40.0, -88.0)] {
            let a = Camera::orbit([1.0, 0.0, 0.5], 5.0, azimuth, elevation, 40.0, 1.5).rolled(20.0);
            let b = Camera::orbit_exact([1.0, 0.0, 0.5], 5.0, azimuth, elevation, 40.0, 1.5).rolled(20.0);
            assert!((0..2).all(|k| (ndc(&a, p)[k] - ndc(&b, p)[k]).abs() < 1e-4));
        }
        // Straight above: the top of the image is towards -Z, turned by the azimuth.
        let above = Camera::orbit_exact([0.0; 3], 5.0, 0.0, 90.0, 40.0, 1.0);
        assert!(ndc(&above, [0.0, 0.0, -1.0])[1] > 0.4 && ndc(&above, [1.0, 0.0, 0.0])[0] > 0.4);
        let turned = Camera::orbit_exact([0.0; 3], 5.0, 90.0, 90.0, 40.0, 1.0);
        assert!(ndc(&turned, [-1.0, 0.0, 0.0])[1] > 0.4);
    }

    #[test]
    fn the_orthographic_projection_maps_its_box_to_clip_space() {
        let view = look_at([0.0, 5.0, 0.0], [0.0; 3], [0.0, 0.0, 1.0]);
        let m = multiply(&orthographic(2.0, 2.0, 1.0, 9.0), &view);
        let project = |p: [f32; 3]| -> [f32; 3] {
            let c: Vec<f32> = (0..4).map(|r| m[0][r] * p[0] + m[1][r] * p[1] + m[2][r] * p[2] + m[3][r]).collect();
            [c[0] / c[3], c[1] / c[3], c[2] / c[3]]
        };
        let near = project([0.0, 4.0, 0.0]);
        let far = project([0.0, -4.0, 0.0]);
        assert!(near[2].abs() < 1e-5 && (far[2] - 1.0).abs() < 1e-5, "{near:?} {far:?}");
        let corner = project([2.0, 0.0, 2.0]);
        assert!((corner[0].abs() - 1.0).abs() < 1e-5 && (corner[1].abs() - 1.0).abs() < 1e-5, "{corner:?}");
    }

    /// Two instances of the same triangle: the near one (red) is drawn BEFORE the far one
    /// (green). Without a depth test, the green would cover the red at the center.
    #[test]
    fn a_triangle_is_rendered_with_depth_and_a_perspective_camera() {
        let Some(e) = engine() else { return };
        let (device, queue) = (e.device(), e.queue());
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let (l, h) = (32u32, 32u32);
        let color = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test.color"),
            size: wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = color.create_view(&Default::default());
        let depth = DepthBuffer::new(device, l, h);

        let mut config = Render3dConfig::new(format);
        config.bindings = vec![BindingKind::Uniform];
        config.layouts = vec![
            VertexLayout { step: wgpu::VertexStepMode::Vertex, stride: 12, attributes: vec![(wgpu::VertexFormat::Float32x3, 0)] },
            VertexLayout {
                step: wgpu::VertexStepMode::Instance,
                stride: 32,
                attributes: vec![(wgpu::VertexFormat::Float32x4, 0), (wgpu::VertexFormat::Float32x4, 16)],
            },
        ];
        let pipeline = Render3dPipeline::compile(device, "test.3d", SHADER, &config).expect("compilation");

        let vertices: [f32; 9] = [-1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 0.0, 1.0, 0.0];
        let instances: [f32; 16] = [
            0.0, 0.0, 1.0, 0.0, /**/ 1.0, 0.0, 0.0, 1.0, // near, red
            0.0, 0.0, -1.0, 0.0, /**/ 0.0, 1.0, 0.0, 1.0, // far, green
        ];
        let buffer = |bytes: &[u8]| {
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: bytes,
                usage: wgpu::BufferUsages::VERTEX,
            })
        };
        let tv = buffer(bytemuck::cast_slice(&vertices));
        let ti = buffer(bytemuck::cast_slice(&instances));
        let camera = Camera::orbit([0.0; 3], 4.0, 0.0, 0.0, 60.0, l as f32 / h as f32);
        let vp = camera.view_projection();

        let mut enc = device.create_command_encoder(&Default::default());
        pipeline.draw(
            device,
            &mut enc,
            &Target3d { color: &view, depth: Some(&depth.view), background: [0.0, 0.0, 1.0, 1.0] },
            &[Binding::Uniform(bytemuck::bytes_of(&vp))],
            &Draw { vertices: &[&tv, &ti], indices: None, vertex_count: 3, instance_count: 2 },
        );
        let aligned_row = (l * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (aligned_row * h) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            color.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(aligned_row), rows_per_image: Some(h) },
            },
            wgpu::Extent3d { width: l, height: h, depth_or_array_layers: 1 },
        );
        queue.submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        readback.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        rx.recv().unwrap().unwrap();
        let d = readback.slice(..).get_mapped_range().unwrap();
        let px = |x: u32, y: u32| -> [u8; 4] { d[(y * aligned_row + x * 4) as usize..][..4].try_into().unwrap() };
        assert_eq!(px(16, 18), [255, 0, 0, 255], "the near triangle must hide the far one");
        assert_eq!(px(1, 1), [0, 0, 255, 255], "the background stays blue outside the triangle");
    }
}
