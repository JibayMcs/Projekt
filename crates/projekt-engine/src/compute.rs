//! Compute passes: a WGSL `@compute` shader that reads textures, writes storage textures
//! and reads/writes storage buffers.
//!
//! Pipelines are cached by key in the engine ([`Context::compute_pipeline`]).
//! Resources are declared in group 0 (see [`crate::bindings`]).

use crate::bindings::{Binding, BindingKind, bind_group_layout, bind_group};
use crate::fullscreen::clean_error;
use crate::fullscreen::shader_guard::{self, Guard, GuardedModule, LOOP_BUDGET, LoopMonitor};
use crate::pass_cache::SlotList;

#[cfg(test)]
thread_local! {
    /// Compute pipelines compiled by this thread.
    pub(crate) static COMPILED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Compute pipeline and its binding layout.
pub struct ComputePipeline {
    pipeline: wgpu::ComputePipeline,
    layout: wgpu::BindGroupLayout,
    types: Vec<BindingKind>,
    /// Overrun flag of the loops, for a user shader that has some.
    monitor: Option<LoopMonitor>,
    /// Loop iterations allowed to one thread in one pass.
    budget: u32,
}

impl ComputePipeline {
    /// Compiles `source` (complete WGSL) and its entry point `input`. The error is a
    /// readable message (including the WGSL line).
    pub fn compile(
        device: &wgpu::Device,
        name: &str,
        source: &str,
        input: &str,
        types: &[BindingKind],
    ) -> Result<Self, String> {
        Self::compile_module(device, name, source, None, input, types)
    }

    /// Like [`compile`](Self::compile) for a source that contains user code: its loops are
    /// bounded per thread (see `shader_guard.rs`), so that an endless one cannot freeze the GPU.
    /// The group 1 is reserved for the overrun flag read by [`loop_warning`](Self::loop_warning).
    pub fn compile_guarded(
        device: &wgpu::Device,
        name: &str,
        source: &str,
        input: &str,
        types: &[BindingKind],
    ) -> Result<Self, String> {
        Self::compile_guarded_passes(device, name, source, input, types, 1)
    }

    /// Like [`compile_guarded`](Self::compile_guarded) for a pipeline run up to `passes` times per
    /// frame: the passes share the budget of one frame, so that an endless loop costs the same
    /// whatever their number.
    pub fn compile_guarded_passes(
        device: &wgpu::Device,
        name: &str,
        source: &str,
        input: &str,
        types: &[BindingKind],
        passes: u32,
    ) -> Result<Self, String> {
        let budget = (LOOP_BUDGET / passes.max(1)).max(1);
        let guarded = shader_guard::create_module(device, name, source, Guard { budget, report: true, user_code: None })?;
        Ok(Self { budget, ..Self::compile_module(device, name, source, Some(guarded), input, types)? })
    }

    /// Like [`compile_guarded_passes`](Self::compile_guarded_passes) for a source that starts with
    /// `user_code` bytes of user code, followed by the code of the engine: only the loops of the
    /// former are bounded, so that using up the budget does not cut the ones of the engine.
    pub(crate) fn compile_guarded_prefix(
        device: &wgpu::Device,
        name: &str,
        source: &str,
        input: &str,
        types: &[BindingKind],
        passes: u32,
        user_code: usize,
    ) -> Result<Self, String> {
        let budget = (LOOP_BUDGET / passes.max(1)).max(1);
        let guarded = shader_guard::create_module(device, name, source, Guard { budget, report: true, user_code: Some(user_code) })?;
        Ok(Self { budget, ..Self::compile_module(device, name, source, Some(guarded), input, types)? })
    }

    /// Warning for the node that owns this pipeline: a loop of its user code was cut in the last
    /// pass read back (one or more frames ago, the GPU is never waited for).
    pub fn loop_warning(&self) -> Option<String> {
        self.monitor.as_ref().filter(|m| m.exceeded()).map(|_| shader_guard::warning_for(self.budget))
    }

    fn compile_module(
        device: &wgpu::Device,
        name: &str,
        source: &str,
        guarded: Option<GuardedModule>,
        input: &str,
        types: &[BindingKind],
    ) -> Result<Self, String> {
        #[cfg(test)]
        COMPILED.with(|c| c.set(c.get() + 1));
        let guard = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let layout = bind_group_layout(device, name, types, wgpu::ShaderStages::COMPUTE);
        let flag_layout =
            guarded.as_ref().is_some_and(|m| m.reports).then(|| LoopMonitor::layout(device, wgpu::ShaderStages::COMPUTE));
        let layouts: Vec<_> = std::iter::once(Some(&layout)).chain(flag_layout.as_ref().map(Some)).collect();
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(name),
            bind_group_layouts: &layouts,
            immediate_size: 0,
        });
        let module = guarded.map(|m| m.module).unwrap_or_else(|| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(name),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        });
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some(name),
            layout: Some(&pipeline_layout),
            module: &module,
            entry_point: Some(input),
            compilation_options: Default::default(),
            cache: None,
        });
        match pollster::block_on(guard.pop()) {
            None => {
                let monitor = flag_layout.map(|l| LoopMonitor::new(device, &l));
                Ok(Self { pipeline, layout, types: types.to_vec(), monitor, budget: LOOP_BUDGET })
            }
            Some(e) => Err(clean_error(&e.to_string())),
        }
    }

    /// Encodes a compute pass of `groups` workgroups (x, y, z).
    pub fn execute(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        bindings: &[Binding<'_>],
        groups: [u32; 3],
    ) {
        let binding = bind_group(device, &self.layout, &self.types, bindings);
        self.record(encoder, &binding, groups);
    }

    /// Like the bind group of [`execute`](Self::execute), reused from the next slot of `slots`.
    pub(crate) fn bind(&self, slots: &mut SlotList, device: &wgpu::Device, queue: &wgpu::Queue, bindings: &[Binding<'_>]) -> wgpu::BindGroup {
        assert_eq!(self.types.len(), bindings.len(), "number of bindings differs from the pipeline's");
        slots.bind(device, queue, &self.layout, bindings)
    }

    /// Encodes the compute pass with a bind group of [`bind`](Self::bind).
    pub(crate) fn record(&self, encoder: &mut wgpu::CommandEncoder, binding: &wgpu::BindGroup, groups: [u32; 3]) {
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
            label: Some("projekt.compute_pass"),
            timestamp_writes: None,
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, binding, &[]);
        if let Some(monitor) = &self.monitor {
            pass.set_bind_group(shader_guard::FLAG_GROUP, monitor.binding(), &[]);
        }
        pass.dispatch_workgroups(groups[0], groups[1], groups[2]);
        drop(pass);
        if let Some(monitor) = &self.monitor {
            monitor.record(encoder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::engine;

    /// Pass 1: the compute writes a gradient into a storage texture. Pass 2: another
    /// compute reads this texture back and copies its pixels into a storage buffer, read
    /// back on the CPU side.
    #[test]
    fn one_compute_writes_a_texture_then_another_reads_it_back() {
        let Some(e) = engine() else { return };
        let (device, queue) = (e.device(), e.queue());
        let format = wgpu::TextureFormat::Rgba8Unorm;
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("test.compute"),
            size: wgpu::Extent3d { width: 8, height: 4, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());

        let writer = ComputePipeline::compile(
            device,
            "test.writer",
            "@group(0) @binding(0) var output: texture_storage_2d<rgba8unorm, write>;
             @compute @workgroup_size(8, 4)
             fn main(@builtin(global_invocation_id) id: vec3<u32>) {
                 textureStore(output, vec2<i32>(id.xy), vec4<f32>(f32(id.x) / 8.0, f32(id.y) / 4.0, 0.5, 1.0));
             }",
            "main",
            &[BindingKind::StorageTexture(format)],
        )
        .expect("compiling the write compute");
        let reader = ComputePipeline::compile(
            device,
            "test.reader",
            "@group(0) @binding(0) var input: texture_2d<f32>;
             @group(0) @binding(1) var<storage, read_write> output: array<vec4<f32>>;
             @compute @workgroup_size(8, 4)
             fn main(@builtin(global_invocation_id) id: vec3<u32>) {
                 output[id.y * 8u + id.x] = textureLoad(input, vec2<i32>(id.xy), 0);
             }",
            "main",
            &[BindingKind::Texture, BindingKind::Storage { read_only: false }],
        )
        .expect("compiling the read compute");

        let size = 8 * 4 * 16;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test.buffer"),
            size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let readback = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("test.readback"),
            size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = device.create_command_encoder(&Default::default());
        writer.execute(device, &mut enc, &[Binding::StorageTexture(&view)], [1, 1, 1]);
        reader.execute(device, &mut enc, &[Binding::Texture(&view), Binding::Storage(&buffer)], [1, 1, 1]);
        enc.copy_buffer_to_buffer(&buffer, 0, &readback, 0, size);
        queue.submit(Some(enc.finish()));
        let (tx, rx) = std::sync::mpsc::channel();
        readback.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        rx.recv().unwrap().unwrap();
        let data = readback.slice(..).get_mapped_range().unwrap();
        let v: &[f32] = bytemuck::cast_slice(&data);
        let px = |x: usize, y: usize| &v[(y * 8 + x) * 4..][..4];
        // Rgba8Unorm quantization: tolerance of one step.
        let approx_eq = |a: f32, b: f32| (a - b).abs() < 1.0 / 255.0 + 1e-4;
        for (x, y) in [(0, 0), (3, 1), (7, 3)] {
            let p = px(x, y);
            assert!(approx_eq(p[0], x as f32 / 8.0), "r en ({x},{y}) : {p:?}");
            assert!(approx_eq(p[1], y as f32 / 4.0), "g en ({x},{y}) : {p:?}");
            assert!(approx_eq(p[2], 0.5) && approx_eq(p[3], 1.0), "b/a en ({x},{y}) : {p:?}");
        }
    }
}
