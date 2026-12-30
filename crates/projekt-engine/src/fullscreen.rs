//! "Fullscreen pass" operators: a WGSL fragment, uniforms computed from the
//! parameters, Texture inputs. Most Texture nodes are written this way in
//! a few dozen lines (see `src/operators/texture_mix.rs`).
//!
//! The WGSL module of an operator is `header(inputs) + fragment`. The header declares:
//! - `u`: the uniforms ([`Uniforms`]: `u.p`, `u.q`, `u.r`, `u.s`, `u.t` free, `u.globals` filled
//!   by the engine with (time, width, height, 0));
//! - `smp`: a linear sampler;
//! - one `texture_2d<f32>` per input, named like the input (`a`, `b`, `input`...);
//! - `VertexOutput` (`pos`, `uv`, `uv` origin at the top left) and the vertex stage `vs`.
//!
//! The fragment defines `@fragment fn fs(in: VertexOutput) -> @location(0) vec4<f32>`.
//!
//! For several passes (blur, feedback), a hand-written operator keeps its
//! working textures ([`Context::create_texture`]) and calls [`Context::draw`]
//! several times with pipelines obtained through [`Context::pipeline`].

use std::marker::PhantomData;

// Declared here because it completes the pipelines of this file; `compute` and `render3d` use it too.
#[path = "shader_guard.rs"]
pub(crate) mod shader_guard;

use crate::bindings::Binding;
use crate::operator::{Context, Operator, Params, OpResult};
use crate::pass_cache::SlotList;
use shader_guard::{Guard, GuardedModule, LOOP_BUDGET, LoopMonitor};

/// Uniforms of a fullscreen operator (`u` in WGSL), 6 x vec4<f32>.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Uniforms {
    pub p: [f32; 4],
    pub q: [f32; 4],
    pub r: [f32; 4],
    /// (time, width, height, 0): filled by [`FullscreenOperator`]; free for whoever
    /// calls [`Context::draw`] directly.
    pub globals: [f32; 4],
    /// Fourth free vec4 (`u.s` in WGSL), zero by default: useful when more than
    /// 12 values are needed (for example two colors and some settings).
    pub s: [f32; 4],
    /// Fifth free vec4 (`u.t` in WGSL), zero by default.
    pub t: [f32; 4],
    /// Sixth free vec4 (`u.v` in WGSL), zero by default: the parameters 9 to 12 of `texture.shader`.
    pub v: [f32; 4],
    /// Seventh free vec4 (`u.w` in WGSL), zero by default: the parameters 13 to 16 of `texture.shader`.
    pub w: [f32; 4],
}

impl Uniforms {
    /// Uniforms with the given `p`, the rest zero.
    pub fn p(p: [f32; 4]) -> Self {
        Self { p, ..Default::default() }
    }
}

/// Common WGSL header, with one texture per input name (bindings 2, 3...).
pub fn header(inputs: &[&str]) -> String {
    let mut s = String::from(
        r#"
struct Uniforms { p: vec4<f32>, q: vec4<f32>, r: vec4<f32>, globals: vec4<f32>, s: vec4<f32>, t: vec4<f32>, v: vec4<f32>, w: vec4<f32> };
@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var smp: sampler;
"#,
    );
    for (i, name) in inputs.iter().enumerate() {
        s.push_str(&format!("@group(0) @binding({}) var {name}: texture_2d<f32>;\n", i + 2));
    }
    s.push_str(
        r#"
struct VertexOutput { @builtin(position) pos: vec4<f32>, @location(0) uv: vec2<f32> };

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VertexOutput {
    let xy = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: VertexOutput;
    o.pos = vec4<f32>(xy * 2.0 - 1.0, 0.0, 1.0);
    o.uv = vec2<f32>(xy.x, 1.0 - xy.y);
    return o;
}
"#,
    );
    s
}

/// Fullscreen render pipeline (one triangle) and its binding layout.
pub struct FullscreenPipeline {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    nb_textures: usize,
    /// Overrun flag of the loops, for a user shader that has some.
    monitor: Option<LoopMonitor>,
}

impl FullscreenPipeline {
    /// Compiles a complete WGSL module (header included, see [`header`]) with `nb_textures`
    /// bound textures, for a target of format `format`. The error is a readable message.
    pub fn compile(
        device: &wgpu::Device,
        name: &str,
        source: &str,
        nb_textures: usize,
        format: wgpu::TextureFormat,
    ) -> Result<Self, String> {
        let dims = vec![wgpu::TextureViewDimension::D2; nb_textures];
        Self::compile_dims(device, name, source, &dims, format)
    }

    /// Like [`compile`](Self::compile) for a source that contains user code: its loops are
    /// bounded (see `shader_guard.rs`), so that an endless one cannot freeze the GPU.
    pub fn compile_guarded(
        device: &wgpu::Device,
        name: &str,
        source: &str,
        nb_textures: usize,
        format: wgpu::TextureFormat,
    ) -> Result<Self, String> {
        Self::compile_with(device, name, source, source, "fs", nb_textures, format)
    }

    /// Like [`compile`](Self::compile), with two sources: `vertex_source` provides `vs`
    /// (usually [`header`] alone), `source_fragment` the entry point `fragment_entry`.
    /// Used when the fragment comes from another language translated to WGSL (see `texture.glsl`).
    /// Both sources must declare the same bindings for the fragment. The fragment is user code:
    /// its loops are bounded, like with [`compile_guarded`](Self::compile_guarded).
    pub fn compile_with(
        device: &wgpu::Device,
        name: &str,
        vertex_source: &str,
        source_fragment: &str,
        fragment_entry: &str,
        nb_textures: usize,
        format: wgpu::TextureFormat,
    ) -> Result<Self, String> {
        Self::compile_with_budget(device, name, vertex_source, source_fragment, fragment_entry, nb_textures, format, LOOP_BUDGET)
    }

    #[allow(clippy::too_many_arguments)]
    fn compile_with_budget(
        device: &wgpu::Device,
        name: &str,
        vertex_source: &str,
        source_fragment: &str,
        fragment_entry: &str,
        nb_textures: usize,
        format: wgpu::TextureFormat,
        budget: u32,
    ) -> Result<Self, String> {
        let dims = vec![wgpu::TextureViewDimension::D2; nb_textures];
        let compile = |report| {
            let guarded = shader_guard::create_module(device, name, source_fragment, Guard { budget, report, user_code: None })
                .map_err(|e| (e, report))?;
            let reports = guarded.reports;
            // A single source: its vertex stage comes from the protected module too.
            let vertex_source = (vertex_source != source_fragment).then_some(vertex_source);
            Self::compile_dims_with(device, name, vertex_source, Some(guarded), fragment_entry, &dims, format).map_err(|e| (e, reports))
        };
        // A device that cannot write a buffer from a fragment only loses the overrun warning.
        match compile(true) {
            Err((_, true)) => compile(false).map_err(|(e, _)| e),
            result => result.map_err(|(e, _)| e),
        }
    }

    /// Like [`compile`](Self::compile), with one texture per entry of `dims` (bindings 2, 3...),
    /// each of the given view dimension: `D2Array` for a texture array sampled by layer.
    pub fn compile_dims(
        device: &wgpu::Device,
        name: &str,
        source: &str,
        dims: &[wgpu::TextureViewDimension],
        format: wgpu::TextureFormat,
    ) -> Result<Self, String> {
        Self::compile_dims_with(device, name, Some(source), None, "fs", dims, format)
    }

    /// Two sources without any protection, to compare the renderings: terminating shaders only.
    #[cfg(test)]
    fn compile_unprotected(
        device: &wgpu::Device,
        name: &str,
        vertex_source: &str,
        source_fragment: &str,
        fragment_entry: &str,
        nb_textures: usize,
        format: wgpu::TextureFormat,
    ) -> Result<Self, String> {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(name),
            source: wgpu::ShaderSource::Wgsl(source_fragment.into()),
        });
        let dims = vec![wgpu::TextureViewDimension::D2; nb_textures];
        Self::compile_dims_with(device, name, Some(vertex_source), Some(GuardedModule { module, reports: false }), fragment_entry, &dims, format)
    }

    /// At least one of the two sources is given: without `guarded_fragment`, `vertex_source`
    /// holds both stages, and the reverse.
    fn compile_dims_with(
        device: &wgpu::Device,
        name: &str,
        vertex_source: Option<&str>,
        guarded_fragment: Option<GuardedModule>,
        fragment_entry: &str,
        dims: &[wgpu::TextureViewDimension],
        format: wgpu::TextureFormat,
    ) -> Result<Self, String> {
        let nb_textures = dims.len();
        let guard = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let input = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let mut inputs = vec![
            input(
                0,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
            input(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
        ];
        for (i, dim) in dims.iter().enumerate() {
            inputs.push(input(
                2 + i as u32,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: *dim,
                    multisampled: false,
                },
            ));
        }
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some(name), entries: &inputs });
        let flag_layout = guarded_fragment
            .as_ref()
            .is_some_and(|m| m.reports)
            .then(|| LoopMonitor::layout(device, wgpu::ShaderStages::FRAGMENT));
        let layouts: Vec<_> = std::iter::once(Some(&layout)).chain(flag_layout.as_ref().map(Some)).collect();
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(name),
            bind_group_layouts: &layouts,
            immediate_size: 0,
        });
        let vertex_module = vertex_source.map(|source| {
            device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(name),
                source: wgpu::ShaderSource::Wgsl(source.into()),
            })
        });
        let guarded_module = guarded_fragment.as_ref().map(|m| &m.module);
        let vertex_module = vertex_module.as_ref().or(guarded_module).expect("one of the two sources");
        let fragment_module = guarded_module.unwrap_or(vertex_module);
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(name),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: vertex_module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: fragment_module,
                entry_point: Some(fragment_entry),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        match pollster::block_on(guard.pop()) {
            None => {
                let monitor = flag_layout.map(|l| LoopMonitor::new(device, &l));
                Ok(Self { pipeline, layout, nb_textures, monitor })
            }
            Some(e) => Err(clean_error(&e.to_string())),
        }
    }

    /// Warning for the node that owns this pipeline: a loop of its user code was cut in the last
    /// pass read back (one or more frames ago, the GPU is never waited for).
    pub fn loop_warning(&self) -> Option<String> {
        self.monitor.as_ref().filter(|m| m.exceeded()).map(|_| shader_guard::warning())
    }

    /// Encodes a pass that draws the fullscreen triangle into `target`. The uniform buffer and
    /// the bind group come from the next slot of `slots`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        slots: &mut SlotList,
        sampler: &wgpu::Sampler,
        target: &wgpu::TextureView,
        uniforms: &Uniforms,
        textures: &[&wgpu::TextureView],
    ) {
        assert_eq!(textures.len(), self.nb_textures, "number of textures differs from the pipeline's");
        let mut inputs = vec![Binding::Uniform(bytemuck::bytes_of(uniforms)), Binding::Sampler(sampler)];
        inputs.extend(textures.iter().map(|t| Binding::Texture(t)));
        let binding = slots.bind(device, queue, &self.layout, &inputs);
        fullscreen_pass(encoder, target, wgpu::Color::TRANSPARENT, Some((&self.pipeline, &binding, self.monitor.as_ref())));
        if let Some(monitor) = &self.monitor {
            monitor.record(encoder);
        }
    }
}

/// A fullscreen pass: clear, then optional draw.
pub(crate) fn fullscreen_pass(
    enc: &mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    clear: wgpu::Color,
    draw: Option<(&wgpu::RenderPipeline, &wgpu::BindGroup, Option<&LoopMonitor>)>,
) {
    let mut p = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("projekt.pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(clear), store: wgpu::StoreOp::Store },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    if let Some((pipeline, binding, monitor)) = draw {
        p.set_pipeline(pipeline);
        p.set_bind_group(0, binding, &[]);
        if let Some(monitor) = monitor {
            p.set_bind_group(shader_guard::FLAG_GROUP, monitor.binding(), &[]);
        }
        p.draw(0..3, 0..1);
    }
}

/// Removes any ANSI escape sequences from an error message.
pub(crate) fn clean_error(msg: &str) -> String {
    let mut s = String::new();
    let mut it = msg.chars().peekable();
    while let Some(c) = it.next() {
        if c == '\u{1b}' && it.peek() == Some(&'[') {
            for d in it.by_ref() {
                if d.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            s.push(c);
        }
    }
    s.trim().to_string()
}

/// An operator with a single fullscreen pass, described by constants and a function.
/// Register it with [`fullscreen!`](crate::fullscreen).
pub trait Fullscreen: 'static {
    /// WGSL fragment (after the [`header`]): defines `fn fs`.
    const FRAGMENT: &'static str;
    /// Texture inputs bound to the shader, in order; each one is a WGSL variable of the
    /// same name. An unconnected input is an empty texture (1x1 transparent).
    const INPUTS: &'static [&'static str] = &[];
    /// Uniforms `u.p`, `u.q`, `u.r` (and `u.globals`, rewritten afterwards by the engine).
    fn uniforms(ctx: &Context<'_>) -> Uniforms;
    /// Does the result depend on time?
    fn time_dependent(_params: &Params<'_>) -> bool {
        false
    }
}

/// Adapter from [`Fullscreen`] to [`Operator`].
pub struct FullscreenOperator<T: Fullscreen>(PhantomData<T>);

impl<T: Fullscreen> Default for FullscreenOperator<T> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<T: Fullscreen> Operator for FullscreenOperator<T> {
    fn time_dependent(&self, params: &Params<'_>) -> bool {
        T::time_dependent(params)
    }

    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let pipeline = ctx.pipeline(std::any::type_name::<T>(), T::INPUTS, || format!("{}{}", header(T::INPUTS), T::FRAGMENT))?;
        let mut u = T::uniforms(ctx);
        u.globals = [ctx.time, output.width as f32, output.height as f32, ctx.dt];
        let views: Vec<wgpu::TextureView> = T::INPUTS.iter().map(|name| ctx.view_or_empty(name)).collect();
        let refs: Vec<&wgpu::TextureView> = views.iter().collect();
        ctx.draw(&pipeline, &output.view, &u, &refs);
        Ok(OpResult::Image)
    }
}

/// Declares a fullscreen operator for a node type:
/// `fullscreen!("texture.mix", Mix);` where `Mix: Fullscreen`.
#[macro_export]
macro_rules! fullscreen {
    ($kind:literal, $type:ty) => {
        $crate::operator!($kind, $crate::FullscreenOperator<$type>);
    };
}
