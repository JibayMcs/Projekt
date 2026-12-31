//! Drawing of the model in the alignment window, on the graphics card: the vertices are the
//! buffers the engine already made for the render, so a heavy model costs nothing more. Drawn
//! aside with its depth, then copied where the interface puts the view.

use std::rc::Rc;
use std::sync::Arc;

use eframe::egui_wgpu::{CallbackResources, CallbackTrait, ScreenDescriptor};
use egui::{PaintCallbackInfo, Rect};
use projekt_engine::geometry::{Geometry, Instance, Vertex};
use wgpu::util::DeviceExt;

use super::scene::{Mat4, Wire};

const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLES: u32 = 4;
/// Shifts (pixels) at which a cloud is drawn again: a point is one pixel wide.
const POINT_SHIFTS: [[f32; 2]; 5] = [[0.0, 0.0], [1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]];

/// An object, by the buffers of the engine.
struct Object {
    vertices: wgpu::Buffer,
    vertex_count: u32,
    indices: wgpu::Buffer,
    index_count: u32,
    instances: wgpu::Buffer,
    instance_count: u32,
}

/// One image of the model.
pub struct Picture {
    objects: Vec<Object>,
    wire: Option<Arc<Wire>>,
    matrix: Mat4,
    light: [f32; 3],
    /// Place of the view in the window (points).
    view: Rect,
    format: wgpu::TextureFormat,
}

impl Picture {
    pub fn new(device: &wgpu::Device, objects: &[Rc<Geometry>], wire: Option<Arc<Wire>>, matrix: Mat4, light: [f32; 3], view: Rect, format: wgpu::TextureFormat) -> Self {
        let object = |g: &Rc<Geometry>| {
            let b = g.mesh.buffers(device);
            Object {
                vertices: b.vertices.clone(),
                vertex_count: g.mesh.vertices.len() as u32,
                indices: b.indices.clone(),
                index_count: b.index_count,
                instances: g.instance_buffer(device).clone(),
                instance_count: g.instances.len() as u32,
            }
        };
        Self { objects: objects.iter().map(object).collect(), wire, matrix, light, view, format }
    }

    /// Size of the view in pixels.
    fn pixels(&self, screen: &ScreenDescriptor) -> [u32; 2] {
        let limit = screen.size_in_pixels;
        [(self.view.width(), limit[0]), (self.view.height(), limit[1])].map(|(v, max)| ((v * screen.pixels_per_point).round().max(1.0) as u32).min(max.max(1)))
    }
}

struct Pipelines {
    faces: wgpu::RenderPipeline,
    points: wgpu::RenderPipeline,
    lines: wgpu::RenderPipeline,
    copy: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    group: wgpu::BindGroup,
    place: wgpu::Buffer,
    copy_layout: wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
}

struct Target {
    size: [u32; 2],
    samples: wgpu::TextureView,
    depth: wgpu::TextureView,
    image: wgpu::TextureView,
    group: wgpu::BindGroup,
}

/// What stays from one image to the next.
struct Kept {
    pipelines: Pipelines,
    target: Option<Target>,
    lines: Option<(Arc<Wire>, wgpu::Buffer)>,
}

/// Uniforms of the scene: the matrix, then the direction of the light.
const UNIFORMS: u64 = 80;
/// Uniforms of the copy: the place of the view, then the encoding.
const PLACE: u64 = 16;

fn uniform(device: &wgpu::Device, size: u64) -> wgpu::Buffer {
    let usage = wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST;
    device.create_buffer(&wgpu::BufferDescriptor { label: Some("projekt.align"), size, usage, mapped_at_creation: false })
}

fn layout(device: &wgpu::Device, entries: &[wgpu::BindGroupLayoutEntry]) -> (wgpu::BindGroupLayout, wgpu::PipelineLayout) {
    let group = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("projekt.align"), entries });
    let pipeline = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("projekt.align"), bind_group_layouts: &[Some(&group)], immediate_size: 0 });
    (group, pipeline)
}

impl Pipelines {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("projekt.align"), source: wgpu::ShaderSource::Wgsl(include_str!("render.wgsl").into()) });
        let position = [wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 }];
        let columns: [wgpu::VertexAttribute; 4] =
            std::array::from_fn(|k| wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16 * k as u64, shader_location: 1 + k as u32 });
        let model = [
            Some(wgpu::VertexBufferLayout { array_stride: size_of::<Vertex>() as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: &position }),
            Some(wgpu::VertexBufferLayout { array_stride: size_of::<Instance>() as u64, step_mode: wgpu::VertexStepMode::Instance, attributes: &columns }),
        ];
        let line = [Some(wgpu::VertexBufferLayout { array_stride: 12, step_mode: wgpu::VertexStepMode::Vertex, attributes: &position })];

        let buffer = |binding: u32, visibility: wgpu::ShaderStages| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        };
        let image = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let (scene_group, scene) = layout(device, &[buffer(0, wgpu::ShaderStages::VERTEX_FRAGMENT)]);
        let (copy_layout, copy) = layout(device, &[image, buffer(1, wgpu::ShaderStages::FRAGMENT)]);

        let pipeline = |vs: &str, fs: &str, buffers: &[Option<wgpu::VertexBufferLayout<'_>>], topology: Option<wgpu::PrimitiveTopology>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("projekt.align"),
                layout: Some(if topology.is_some() { &scene } else { &copy }),
                vertex: wgpu::VertexState { module: &module, entry_point: Some(vs), compilation_options: Default::default(), buffers },
                primitive: wgpu::PrimitiveState { topology: topology.unwrap_or_default(), ..Default::default() },
                depth_stencil: topology.map(|_| wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState { count: if topology.is_some() { SAMPLES } else { 1 }, ..Default::default() },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState { format: if topology.is_some() { FORMAT } else { format }, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let uniforms = uniform(device, UNIFORMS);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("projekt.align"),
            layout: &scene_group,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() }],
        });
        Self {
            faces: pipeline("vs_model", "fs_faces", &model, Some(wgpu::PrimitiveTopology::TriangleList)),
            points: pipeline("vs_model", "fs_points", &model, Some(wgpu::PrimitiveTopology::PointList)),
            lines: pipeline("vs_lines", "fs_lines", &line, Some(wgpu::PrimitiveTopology::LineList)),
            copy: pipeline("vs_copy", "fs_copy", &[], None),
            uniforms,
            group,
            place: uniform(device, PLACE),
            copy_layout,
            format,
        }
    }

    fn target(&self, device: &wgpu::Device, size: [u32; 2]) -> Target {
        let texture = |format: wgpu::TextureFormat, samples: u32, usage: wgpu::TextureUsages| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("projekt.align"),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | usage,
                view_formats: &[],
            });
            texture.create_view(&Default::default())
        };
        let image = texture(FORMAT, 1, wgpu::TextureUsages::TEXTURE_BINDING);
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("projekt.align"),
            layout: &self.copy_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&image) },
                wgpu::BindGroupEntry { binding: 1, resource: self.place.as_entire_binding() },
            ],
        });
        let none = wgpu::TextureUsages::empty();
        Target { size, samples: texture(FORMAT, SAMPLES, none), depth: texture(DEPTH, SAMPLES, none), image, group }
    }
}

impl CallbackTrait for Picture {
    fn prepare(&self, device: &wgpu::Device, queue: &wgpu::Queue, screen: &ScreenDescriptor, encoder: &mut wgpu::CommandEncoder, resources: &mut CallbackResources) -> Vec<wgpu::CommandBuffer> {
        if resources.get::<Kept>().is_none_or(|k| k.pipelines.format != self.format) {
            resources.insert(Kept { pipelines: Pipelines::new(device, self.format), target: None, lines: None });
        }
        let Some(Kept { pipelines, target, lines }) = resources.get_mut::<Kept>() else { return Vec::new() };
        let size = self.pixels(screen);
        if target.as_ref().is_none_or(|t| t.size != size) {
            *target = Some(pipelines.target(device, size));
        }
        let Some(target) = target else { return Vec::new() };
        match &self.wire {
            Some(w) if w.segments.is_empty() => *lines = None,
            Some(w) if lines.as_ref().is_none_or(|(of, _)| !Arc::ptr_eq(of, w)) => {
                let contents = bytemuck::cast_slice(&w.segments);
                let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("projekt.align"), contents, usage: wgpu::BufferUsages::VERTEX });
                *lines = Some((w.clone(), buffer));
            }
            Some(_) => {}
            None => *lines = None,
        }
        let mut values: Vec<f32> = self.matrix.iter().flatten().copied().collect();
        values.extend(self.light);
        values.push(0.0);
        queue.write_buffer(&pipelines.uniforms, 0, bytemuck::cast_slice(&values));
        let origin = self.view.min * screen.pixels_per_point;
        let linear = if self.format.is_srgb() { 1.0 } else { 0.0 };
        queue.write_buffer(&pipelines.place, 0, bytemuck::cast_slice(&[origin.x.round(), origin.y.round(), linear, 0.0f32]));

        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("projekt.align"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.samples,
                depth_slice: None,
                resolve_target: Some(&target.image),
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color { r: 0.059, g: 0.063, b: 0.075, a: 1.0 }), store: wgpu::StoreOp::Discard },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &pipelines.group, &[]);
        let [w, h] = size.map(|v| v as f32);
        for o in self.objects.iter().filter(|o| o.vertex_count > 0 && o.instance_count > 0) {
            pass.set_vertex_buffer(0, o.vertices.slice(..));
            pass.set_vertex_buffer(1, o.instances.slice(..));
            if o.index_count > 0 {
                pass.set_pipeline(&pipelines.faces);
                pass.set_index_buffer(o.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(0..o.index_count, 0, 0..o.instance_count);
            } else {
                pass.set_pipeline(&pipelines.points);
                for [x, y] in POINT_SHIFTS {
                    pass.set_viewport(x, y, w, h, 0.0, 1.0);
                    pass.draw(0..o.vertex_count, 0..o.instance_count);
                }
                pass.set_viewport(0.0, 0.0, w, h, 0.0, 1.0);
            }
        }
        if let Some((wire, buffer)) = lines {
            pass.set_pipeline(&pipelines.lines);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.draw(0..2 * wire.segments.len() as u32, 0..1);
        }
        Vec::new()
    }

    fn paint(&self, _info: PaintCallbackInfo, pass: &mut wgpu::RenderPass<'static>, resources: &CallbackResources) {
        let Some(Kept { pipelines, target: Some(target), .. }) = resources.get::<Kept>() else { return };
        pass.set_pipeline(&pipelines.copy);
        pass.set_bind_group(0, &target.group, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::{Capture, Lens, analyse};
    use super::*;
    use projekt_engine::geometry::{Mesh, cube};
    use projekt_graph::camera::CameraSettings;

    /// The pixels of the view, drawn like the interface does.
    fn draw(device: &wgpu::Device, queue: &wgpu::Queue, picture: &Picture, size: u32) -> Vec<[u8; 4]> {
        let screen = ScreenDescriptor { size_in_pixels: [size; 2], pixels_per_point: 1.0 };
        let mut resources = CallbackResources::default();
        let extent = wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 };
        let surface = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let bytes = u64::from(size * size * 4);
        let read = device.create_buffer(&wgpu::BufferDescriptor { label: None, size: bytes, usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ, mapped_at_creation: false });
        let mut encoder = device.create_command_encoder(&Default::default());
        picture.prepare(device, queue, &screen, &mut encoder, &mut resources);
        {
            let view = surface.create_view(&Default::default());
            let mut pass = encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: None,
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment { view: &view, depth_slice: None, resolve_target: None, ops: Default::default() })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                })
                .forget_lifetime();
            let info = PaintCallbackInfo { viewport: picture.view, clip_rect: picture.view, pixels_per_point: 1.0, screen_size_px: [size; 2] };
            picture.paint(info, &mut pass, &resources);
        }
        let layout = wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size * 4), rows_per_image: None };
        encoder.copy_texture_to_buffer(surface.as_image_copy(), wgpu::TexelCopyBufferInfo { buffer: &read, layout }, extent);
        queue.submit([encoder.finish()]);
        read.slice(..).map_async(wgpu::MapMode::Read, |r| r.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let data = read.slice(..).get_mapped_range().unwrap();
        data.as_chunks::<4>().0.to_vec()
    }

    #[test]
    fn the_model_is_drawn_where_its_vertices_are_picked() {
        let Ok(engine) = projekt_engine::Engine::new_headless() else { return };
        let (device, queue) = (engine.device(), engine.queue());
        let lens = Lens::new(&CameraSettings { azimuth: 35.0, elevation: 25.0, distance: 4.0, ..Default::default() }, 1.0);
        let corners = Mesh::points(cube([1.0; 3], 1).vertices, None);
        for (mesh, cloud) in [(cube([1.0; 3], 1), false), (corners, true)] {
            let objects = [Rc::new(Geometry::from_mesh(mesh))];
            let wire = analyse(Capture::default().follow(objects.to_vec()).unwrap()).unwrap().wire;
            let size = 256u32;
            let view = Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(size as f32));
            let picture = Picture::new(device, &objects, Some(wire), lens.matrix(1.0, 10.0), [0.0, 0.0, 1.0], view, FORMAT);
            let pixels = draw(device, queue, &picture, size);
            // Bright at the nearest corner (lines or points), empty in the corner of the view.
            let near = lens.image([0.5, 0.5, 0.5]).unwrap().map(|v| (v * f64::from(size)) as i32);
            let brightest = (-2..=2).flat_map(|y| (-2..=2).map(move |x| (x, y))).map(|(x, y)| pixels[((near[1] + y) * size as i32 + near[0] + x) as usize][0]).max();
            assert!(brightest > Some(140), "{brightest:?}");
            assert!(pixels[0][0] < 20, "{:?}", pixels[0]);
            // A face between the lines, nothing between the points.
            let face = lens.image([0.2, 0.1, 0.5]).unwrap().map(|v| (v * f64::from(size)) as usize);
            assert_eq!(pixels[face[1] * size as usize + face[0]][0] > 30, !cloud);
        }
    }
}
